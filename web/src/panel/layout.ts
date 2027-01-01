import type {Placement, Tile, TileSize} from '@/protocol';

// The desk beside a chat: 4 columns and 6 rows a page, the same on computers and phones. Which plugins there are is
// everybody's, where they lie is one's own.

export const COLS = 4, ROWS = 6;
export const SPAN: Record<TileSize, [number, number]> = {icon: [1, 1], small: [2, 2], wide: [4, 2], large: [4, 4]};
export interface Spot extends Tile { col: number; row: number }

export const STATUS = 'c_status';
/** Without a card there is nothing to show but its icon. */
export const hasCard = (p: Placement) => !p.disabled && (Boolean(p.card) || p.component_id === STATUS);
const usual = (p: Placement): TileSize => (!hasCard(p) ? 'icon' : p.component_id === STATUS || p.component_id === 'c_todo' ? 'wide' : 'small');

/** Everything that is there, in one's own order; what was not laid out yet comes last. */
export function tilesOf(there: Placement[], desk: Tile[] | null | undefined): Tile[] {
  const by = new Map(there.map(p => [p.id, p])), laid = (desk ?? []).filter((t, k, all) => by.has(t.id) && all.findIndex(o => o.id === t.id) === k);
  const rest = there.filter(p => !laid.some(t => t.id === p.id)).map(p => ({id: p.id, size: usual(p)}));
  return [...laid.map(t => (hasCard(by.get(t.id)!) ? t : {...t, size: 'icon' as const})), ...rest];
}
/** Each in the first free place of the page, in their order; what does not fit any more begins the next page. */
export function pack(tiles: Tile[]): Spot[][] {
  const pages: Spot[][] = [[]];
  let taken = new Set<number>();
  for (const tile of tiles) {
    let at = place(tile.size, taken);
    if (!at) { pages.push([]); taken = new Set(); at = place(tile.size, taken)!; }
    const [w, h] = SPAN[tile.size];
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) taken.add((at.row + y) * COLS + at.col + x);
    pages.at(-1)!.push({...tile, ...at});
  }
  return pages;
}
function place(size: TileSize, taken: Set<number>) {
  const [w, h] = SPAN[size];
  for (let row = 0; row + h <= ROWS; row++) for (let col = 0; col + w <= COLS; col += w) {
    let free = true;
    for (let y = 0; free && y < h; y++) for (let x = 0; free && x < w; x++) free = !taken.has((row + y) * COLS + col + x);
    if (free) return {row, col};
  }
  return null;
}
/** `id` takes the place of `over` in the order, the others move up. */
export function moveTo(tiles: Tile[], id: string, over: string): Tile[] {
  const from = tiles.findIndex(t => t.id === id), to = tiles.findIndex(t => t.id === over);
  if (from < 0 || to < 0 || from === to) return tiles;
  const next = tiles.slice(), [held] = next.splice(from, 1);
  next.splice(to, 0, held);
  return next;
}

/** What was open beside each chat, on this device. */
export interface Seat { open: string | null; page: number }
const key = (chat: string) => `fan-desk:${chat}`;
export function seatOf(chat: string): Seat {
  try { return {open: null, page: 0, ...JSON.parse(localStorage.getItem(key(chat)) ?? '{}')}; } catch { return {open: null, page: 0}; }
}
export function keepSeat(chat: string, change: Partial<Seat>) {
  try { localStorage.setItem(key(chat), JSON.stringify({...seatOf(chat), ...change})); } catch { /* no room: it is only a convenience */ }
}
