import {useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode} from 'react';
import {useNavigate} from 'react-router-dom';
import {DndContext, DragOverlay, MeasuringStrategy, MouseSensor, pointerWithin, TouchSensor, useDraggable, useDroppable, useSensor, useSensors, type CollisionDetection, type DragMoveEvent, type DragOverEvent} from '@dnd-kit/core';
import {AppWindow, LayoutGrid, Maximize, Minus, Plus, RectangleHorizontal, Square} from 'lucide-react';
import {api} from '@/api';
import type {Placement, Tile, TileSize} from '@/protocol';
import {chatName, closedOf, placedIn, useHome} from '@/sync/select';
import {setPref, useStore, type Chat} from '@/sync/store';
import {BackButton, Btn, Empty, Ic} from '@/ui/parts';
import {attempt, MenuAt} from '@/ui/popups';
import {addComponent} from './Add';
import {AppIcon} from './AppIcon';
import {PluginCard} from './cards';
import {hasCard, keepSeat, moveTo, pack, seatOf, SPAN, STATUS, tilesOf, type Spot} from './layout';
import {mayArrange, removePlugin} from './Panel';
import {StatusCard} from './status';

const SIZES = [['icon', AppWindow, '图标'], ['small', Square, '小，2 × 2'], ['wide', RectangleHorizontal, '中，4 × 2'], ['large', Maximize, '大，4 × 4']] as const;
const HOLD = 450, EDGE = 28, TURN = 500;

/** The plugins of a chat, laid out like the first screen of a phone. `up`: as a page of its own. */
export function Desk({chat, up, onOpen}: {chat: Chat; up?: string; onOpen: (p: Placement) => void}) {
  const s = useStore(), go = useNavigate(), home = useHome(chat), there = placedIn(home), may = mayArrange(chat, s.me?.id) && !closedOf(s, chat), desk = s.prefs[home.id]?.desk;
  const [editing, setEditing] = useState(false), [moved, setMoved] = useState<Tile[] | null>(null), [held, setHeld] = useState<string | null>(null), [menu, setMenu] = useState<{id: string; at: HTMLElement} | null>(null);
  const tiles = moved ?? tilesOf(there, desk), pages = pack(tiles), by = new Map(there.map(p => [p.id, p]));
  const strip = useRef<HTMLDivElement>(null), [page, setPage] = useState(() => seatOf(chat.id).page), hold = useRef(0), quiet = useRef(false), turn = useRef<{to: number; timer: number} | null>(null);
  const show = (n: number, behavior: ScrollBehavior = 'smooth') => strip.current?.scrollTo({left: n * strip.current.clientWidth, behavior});
  useLayoutEffect(() => { show(seatOf(chat.id).page, 'instant'); }, [chat.id]);
  useEffect(() => () => { clearTimeout(hold.current); clearTimeout(turn.current?.timer); }, []);
  const scrolled = () => { const n = Math.round(strip.current!.scrollLeft / Math.max(1, strip.current!.clientWidth)); if (n !== page) { setPage(n); keepSeat(chat.id, {page: n}); } };

  const save = async (next: Tile[]) => {
    setPref(home.id, {desk: next});
    setMoved(null);
    if (!await attempt(api('PATCH', `/chats/${home.id}`, {desk: next}))) setPref(home.id, {desk});
  };
  // Held down, everything can be moved. The click that ends the hold opens nothing.
  const down = (e: React.PointerEvent) => {
    if (editing || e.button) return;
    const {clientX: x, clientY: y} = e, stop = () => { clearTimeout(hold.current); removeEventListener('pointermove', far); removeEventListener('pointerup', stop); removeEventListener('pointercancel', stop); }, far = (m: PointerEvent) => { if (Math.hypot(m.clientX - x, m.clientY - y) > 8) stop(); };
    quiet.current = false;
    hold.current = window.setTimeout(() => { quiet.current = true; setEditing(true); stop(); }, HOLD);
    addEventListener('pointermove', far); addEventListener('pointerup', stop); addEventListener('pointercancel', stop);
  };

  const sensors = useSensors(useSensor(MouseSensor, {activationConstraint: {distance: 6}}), useSensor(TouchSensor, {activationConstraint: {delay: 140, tolerance: 8}}));
  // The tile under the pointer; on an empty place, the page.
  const hit: CollisionDetection = args => { const all = pointerWithin(args), tile = all.filter(c => !String(c.id).startsWith('page:')); return tile.length ? tile : all; };
  const stay = () => { clearTimeout(turn.current?.timer); turn.current = null; };
  const over = ({active, over}: DragOverEvent) => {
    const id = String(active.id), to = String(over?.id ?? '');
    if (!to || to === id) return;
    // An empty place of another page is its end; one of the same page is only on the way.
    const there = to.startsWith('page:') ? pages[Number(to.slice(5))] : null;
    if (there?.some(t => t.id === id)) return;
    const last = there ? there.at(-1)?.id : to;
    if (last) setMoved(moveTo(tiles, id, last));
  };
  const move = ({active}: DragMoveEvent) => {
    const box = strip.current!.getBoundingClientRect(), at = active.rect.current.translated;
    if (!at) return;
    const to = at.left < box.left - EDGE ? page - 1 : at.right > box.right + EDGE ? page + 1 : page;
    if (to === page || to < 0 || to >= pages.length) { stay(); return; }
    if (turn.current?.to !== to) { stay(); turn.current = {to, timer: window.setTimeout(() => { show(to); turn.current = null; }, TURN)}; }
  };
  const end = () => { stay(); setHeld(null); if (moved) void save(moved); };

  const face = (t: Tile): ReactNode => {
    const p = by.get(t.id)!;
    if (t.size === 'icon') return <span className="tileicon"><AppIcon of={p} size={46} /><span className={`cut${p.disabled ? ' bad' : ''}`}>{p.disabled ? '已停用' : p.name}</span></span>;
    return <span className="tilecard">{p.component_id === STATUS ? <StatusCard chat={chat} size={t.size} /> : <PluginCard chat={chat} placement={p} size={t.size} />}</span>;
  };
  const tile = (t: Spot) => {
    const p = by.get(t.id)!;
    if (editing) return (
      <Movable key={t.id} spot={t} held={held === t.id}>
        <div className="pointer-events-none h-full" inert>{face(t)}</div>
        <button type="button" className="tilecover" aria-label={`调整${p.name}`} onClick={e => setMenu({id: t.id, at: e.currentTarget})} />
        {may ? <button type="button" className="tileminus tap" aria-label={`移除${p.name}`} onClick={() => void removePlugin(p)}><Minus className="i" /></button> : null}
      </Movable>
    );
    return <div key={t.id} className="tile" style={placeOf(t)}><button type="button" className="tilecover" aria-label={p.name} onClick={() => { if (!quiet.current) onOpen(p); }} />{face(t)}</div>;
  };
  const chosen = menu && tiles.find(t => t.id === menu.id), chosenPlace = menu && by.get(menu.id);
  const button = editing ? <span className="flex items-center gap-1">{may ? <Ic icon={Plus} label="添加插件" onClick={() => addComponent(chat.id, go)} /> : null}<Btn kind="main" size="sm" onClick={() => setEditing(false)}>完成</Btn></span> : <Ic icon={LayoutGrid} label="摆放插件" onClick={() => setEditing(true)} />;
  return (
    <>
      {up ? <header className="hd pl-1.5!"><BackButton up={up} /><span className="rm"><span className="t">{editing ? '摆放插件' : '插件'}</span><span className="sub">{chatName(s, chat)}</span></span>{button}</header>
        : <header className="flex h-12 flex-none items-center justify-between pr-2.5 pl-4"><b className="font-semibold">{editing ? '摆放插件' : '插件'}</b>{button}</header>}
      {tiles.length ? null : <Empty>暂无插件</Empty>}
      <DndContext sensors={sensors} collisionDetection={hit} autoScroll={false} measuring={{droppable: {strategy: MeasuringStrategy.Always}}}
        onDragStart={e => { setHeld(String(e.active.id)); setMenu(null); }} onDragOver={over} onDragMove={move} onDragEnd={end} onDragCancel={() => { stay(); setHeld(null); setMoved(null); }}>
        <div ref={strip} className="desk" onScroll={scrolled} onPointerDown={down} onContextMenu={e => e.preventDefault()}>
          {pages.map((spots, n) => <DeskPage key={n} n={n}>{spots.map(tile)}</DeskPage>)}
        </div>
        <DragOverlay dropAnimation={{duration: 160}}>{held && by.has(held) ? <div className="tile h-full" inert>{face(tiles.find(t => t.id === held)!)}</div> : null}</DragOverlay>
      </DndContext>
      <div className="dots">{pages.length > 1 ? pages.map((_, n) => <button key={n} type="button" className="tap" aria-label={`第 ${n + 1} 页`} aria-current={n === Math.min(page, pages.length - 1) || undefined} onClick={() => show(n)} />) : null}</div>
      <MenuAt anchor={menu?.at ?? null} onClose={() => setMenu(null)} items={() => (chosenPlace && hasCard(chosenPlace)
        ? SIZES.map(([size, icon, label]) => ({icon, label, chosen: chosen?.size === size, on: () => void save(tiles.map(t => (t.id === menu!.id ? {...t, size: size as TileSize} : t)))}))
        : [{icon: AppWindow, label: '图标', chosen: true}])} />
    </>
  );
}
const placeOf = ({col, row, size}: Spot): CSSProperties => ({gridColumn: `${col + 1} / span ${SPAN[size][0]}`, gridRow: `${row + 1} / span ${SPAN[size][1]}`});
function DeskPage({n, children}: {n: number; children: ReactNode}) {
  const {setNodeRef} = useDroppable({id: `page:${n}`});
  return <div className="deskpage"><div ref={setNodeRef}>{children}</div></div>;
}
function Movable({spot, held, children}: {spot: Spot; held: boolean; children: ReactNode}) {
  const drag = useDraggable({id: spot.id}), drop = useDroppable({id: spot.id});
  return <div ref={el => { drag.setNodeRef(el); drop.setNodeRef(el); }} {...drag.listeners} className="tile moving" style={{...placeOf(spot), opacity: held ? .25 : undefined}}>{children}</div>;
}
