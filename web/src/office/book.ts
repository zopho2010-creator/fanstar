import JSZip from 'jszip';
import {format, formatColor, getFormatFromId, isDateFormat} from 'numfmt';

// Reads an Excel file (.xlsx) as far as it is shown: values as they were last worked out, number formats, widths, merged cells,
// colours and lines. Nothing is calculated and no macro is looked at.

export interface Look { bold?: boolean; italic?: boolean; strike?: boolean; under?: boolean; size?: number; color?: string; fill?: string; across?: string; down?: string; wrap?: boolean; indent?: number; lines?: Partial<Record<Side, string>> }
export interface Cell { text: string; look: number; number?: boolean; /** Written without a format of its own: as many digits as there is room for. */ plain?: number; color?: string; /** A formula nobody has worked out yet. */ open?: boolean }
export interface Merge { top: number; left: number; bottom: number; right: number }
export interface Sheet {
  rows: Map<number, Map<number, Cell>>; looks: Look[]; merges: Merge[];
  /** Of each row and column, in dots of the screen. */
  heights: number[]; widths: number[];
  /** Something is drawn on it, which is not shown. */
  drawn: boolean; open: boolean; cut: boolean;
}
export interface Book { names: string[]; sheet: (n: number) => Promise<Sheet> }
type Side = 'left' | 'right' | 'top' | 'bottom';

/** What a phone can still hold. */
const MOST_XML = 60 << 20, MOST_ROWS = 20_000, MOST_COLUMNS = 300;
const TOO_LARGE = '表格过大，请下载后查看';

// ---- XML, only what these files need: one tag after the other, with the text behind it

interface Tag { name: string; close: boolean; empty: boolean; attrs: string; text: string }
const PLAIN: Record<string, string> = {amp: '&', lt: '<', gt: '>', quot: '"', apos: "'"};
const clear = (s: string) => (s.includes('&') ? s.replace(/&(?:#x([0-9a-f]+)|#(\d+)|(\w+));/gi, (all, hex, dec, name) => (hex || dec ? String.fromCodePoint(Math.min(0x10ffff, parseInt(hex ?? dec, hex ? 16 : 10))) : PLAIN[name] ?? all)) : s);
function* tags(xml: string): Generator<Tag> {
  const each = /<(\/?)(?:[\w.-]+:)?([\w.-]+)((?:\s+[\w:.-]+\s*=\s*(?:"[^"]*"|'[^']*'))*)\s*(\/?)>([^<]*)/g;
  for (let m = each.exec(xml); m; m = each.exec(xml)) yield {close: Boolean(m[1]), name: m[2], attrs: m[3], empty: Boolean(m[4]), text: m[5]};
}
const attr = (attrs: string, name: string) => { const m = new RegExp(`(?:^|\\s)(?:[\\w.-]+:)?${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)')`).exec(attrs); return m ? clear(m[1] ?? m[2]) : undefined; };
const on = (attrs: string, name = 'val') => { const v = attr(attrs, name); return v === undefined || v === '1' || v === 'true'; };
/** Excel writes characters XML does not allow like this. */
const words = (s: string) => clear(s).replace(/_x([0-9A-F]{4})_/g, (_, hex) => String.fromCharCode(parseInt(hex, 16)));

/** Texts with parts that look different are put together; how something is pronounced is left out. */
function strings(xml: string): string[] {
  const all: string[] = [];
  let said = '', aside = false;
  for (const t of tags(xml)) {
    if (t.name === 'si') { if (t.close || t.empty) { all.push(said); said = ''; } }
    else if (t.name === 'rPh') aside = !t.close && !t.empty;
    else if (t.name === 't' && !t.close && !aside) said += words(t.text);
  }
  return all;
}

// ---- looks

const INDEXED = '000000 FFFFFF FF0000 00FF00 0000FF FFFF00 FF00FF 00FFFF 000000 FFFFFF FF0000 00FF00 0000FF FFFF00 FF00FF 00FFFF 800000 008000 000080 808000 800080 008080 C0C0C0 808080 9999FF 993366 FFFFCC CCFFFF 660066 FF8080 0066CC CCCCFF 000080 FF00FF FFFF00 00FFFF 800080 800000 008080 0000FF 00CCFF CCFFFF CCFFCC FFFF99 99CCFF FF99CC CC99FF FFCC99 3366FF 33CCCC 99CC00 FFCC00 FF9900 FF6600 666699 969696 003366 339966 003300 333300 993300 993366 333399 333333'.split(' ');
/** The colours of the theme in the order cells name them: the two pairs of light and dark are the other way round there. */
function theme(xml: string): string[] {
  const all: string[] = [];
  let inside = false;
  for (const t of tags(xml)) {
    if (t.name === 'clrScheme') { if (t.close) break; inside = true; }
    else if (inside && (t.name === 'srgbClr' || t.name === 'sysClr') && !t.close) all.push(attr(t.attrs, t.name === 'srgbClr' ? 'val' : 'lastClr') ?? '000000');
  }
  return all.length >= 4 ? [all[1], all[0], all[3], all[2], ...all.slice(4)] : ['FFFFFF', '000000', 'E7E6E6', '44546A'];
}
function colour(attrs: string, scheme: string[]): string | undefined {
  const rgb = attr(attrs, 'rgb'), of = attr(attrs, 'theme'), nth = attr(attrs, 'indexed'), tint = Number(attr(attrs, 'tint') ?? 0);
  const hex = rgb ? rgb.slice(-6) : of !== undefined ? scheme[Number(of)] : nth !== undefined ? INDEXED[Number(nth)] : undefined;
  if (!hex || !/^[0-9a-f]{6}$/i.test(hex)) return undefined;
  const part = (k: number) => { const v = parseInt(hex.slice(k, k + 2), 16); return Math.round(tint < 0 ? v * (1 + tint) : v + (255 - v) * tint); };
  return tint ? `rgb(${part(0)}, ${part(2)}, ${part(4)})` : `#${hex}`;
}
interface Styles { looks: Look[]; formats: string[] }
function styles(xml: string, scheme: string[]): Styles {
  const own = new Map<number, string>(), fonts: Look[] = [], fills: Array<string | undefined> = [], borders: Array<Look['lines']> = [], looks: Look[] = [], formats: string[] = [];
  let at = '', font: Look = {}, fill: string | undefined, solid = false, lines: NonNullable<Look['lines']> = {}, side: Side | null = null, kind = '';
  for (const t of tags(xml)) {
    const {name, attrs} = t, begins = !t.close;
    if (['fonts', 'fills', 'borders', 'cellXfs', 'dxfs', 'cellStyleXfs', 'cellStyles'].includes(name)) { at = begins && !t.empty ? name : ''; continue; }
    if (name === 'numFmt' && begins && !at) own.set(Number(attr(attrs, 'numFmtId')), attr(attrs, 'formatCode') ?? 'General');
    if (at === 'fonts') {
      if (name === 'font') { if (begins) font = {}; if (t.close || t.empty) fonts.push(font); }
      else if (begins) {
        if (name === 'b') font.bold = on(attrs); else if (name === 'i') font.italic = on(attrs); else if (name === 'strike') font.strike = on(attrs); else if (name === 'u') font.under = attr(attrs, 'val') !== 'none';
        else if (name === 'sz') font.size = Number(attr(attrs, 'val')); else if (name === 'color') font.color = colour(attrs, scheme);
      }
    } else if (at === 'fills') {
      if (name === 'fill') { if (begins) { fill = undefined; solid = false; } if (t.close || t.empty) fills.push(fill); }
      else if (name === 'patternFill' && begins) solid = !['none', undefined].includes(attr(attrs, 'patternType'));
      else if (begins && ((name === 'fgColor' && solid) || (name === 'color' && !fill))) fill = colour(attrs, scheme);
    } else if (at === 'borders') {
      if (name === 'border') { if (begins) lines = {}; if (t.close || t.empty) borders.push(Object.keys(lines).length ? lines : undefined); }
      else if (['left', 'right', 'top', 'bottom'].includes(name)) {
        side = null;
        const style = begins && attr(attrs, 'style');
        if (style && style !== 'none') {
          kind = `${/medium|thick|double/.test(style) ? 2 : 1}px ${/dash/i.test(style) ? 'dashed' : /dot|hair/i.test(style) ? 'dotted' : 'solid'}`;
          lines[name as Side] = `${kind} #000000`;
          if (!t.empty) side = name as Side;
        }
      } else if (name === 'color' && begins && side) { const c = colour(attrs, scheme); if (c) lines[side] = `${kind} ${c}`; }
    } else if (at === 'cellXfs') {
      if (name === 'xf' && begins) {
        const n = (key: string) => Number(attr(attrs, key) ?? 0), id = n('numFmtId');
        looks.push({...fonts[n('fontId')], fill: fills[n('fillId')], lines: borders[n('borderId')]});
        formats.push(own.get(id) ?? getFormatFromId(id, 'zh-CN') ?? 'General');
      } else if (name === 'alignment' && begins && looks.length) {
        const look = looks.at(-1)!;
        Object.assign(look, {across: attr(attrs, 'horizontal'), down: attr(attrs, 'vertical'), wrap: attr(attrs, 'wrapText') !== undefined && on(attrs, 'wrapText'), indent: Number(attr(attrs, 'indent') ?? 0)});
      }
    }
  }
  return {looks: looks.length ? looks : [{}], formats: formats.length ? formats : ['General']};
}

// ---- one sheet

/** AB12 -> [11, 27] */
export function place(ref: string): [row: number, column: number] {
  let column = 0, k = 0;
  for (; k < ref.length; k++) { const c = ref.charCodeAt(k) & 0xdf; if (c < 65 || c > 90) break; column = column * 26 + c - 64; }
  return [Number(ref.slice(k)) - 1, column - 1];
}
export const columnName = (n: number): string => (n < 26 ? '' : columnName(Math.floor(n / 26) - 1)) + String.fromCharCode(65 + n % 26);
const WIDTH = 8.43, dots = (chars: number) => Math.round(chars * 7 + 5), HEIGHT = 20;
/** How wide a text is, in the characters widths are counted in: ours are twice as wide as Latin ones. */
export const broad = (text: string) => { let n = 0; for (const c of text) n += c.codePointAt(0)! > 0x2e7f ? 2 : 1; return n; };

function read(xml: string, shared: string[], {looks, formats}: Styles, epoch1904: boolean): Sheet {
  const rows: Sheet['rows'] = new Map(), merges: Merge[] = [], heights: number[] = [], widths: number[] = [];
  const given: Array<{from: number; to: number; wide: number}> = [], set = new Set<number>();
  let usual = dots(WIDTH), high = HEIGHT, row = -1, column = -1, last = -1, far = -1, cell: {type?: string; look: number; value?: string; said: string; formula?: string} | null = null, aside = false, drawn = false, open = false, cut = false, line: Map<number, Cell> | undefined;
  const keep = () => {
    if (!cell || !line) return;
    const {type, look, value, formula} = cell, pattern = formats[look] ?? 'General', options = {locale: 'zh-CN', epoch1904, throws: false, nbsp: false};
    let one: Cell | undefined;
    if (type === 's') one = {text: shared[Number(value)] ?? '', look};
    else if (type === 'inlineStr') one = {text: cell.said, look};
    else if (value === undefined || value === '') { if (formula) { one = {text: `=${formula}`, look, open: true}; open = true; } }
    else if (type === 'b') one = {text: value === '1' ? 'TRUE' : 'FALSE', look};
    else if (type === 'str' || type === 'e') one = {text: words(value), look};
    else if (type === 'd') one = {text: value.replace('T', ' ').replace(/(\.\d+)?Z?$/, ''), look};
    else {
      const n = Number(value), color = pattern.includes('[') ? formatColor(pattern, n, options as never) : undefined;
      one = {text: Number.isFinite(n) ? format(pattern, n, options) : value, look, number: true, plain: pattern === 'General' && !Number.isInteger(n) ? n : undefined, color: typeof color === 'string' ? color : undefined};
      if (isDateFormat(pattern) && /^#+$/.test(one.text)) one.text = value;
    }
    if (one || looks[look]?.fill || looks[look]?.lines) { line.set(column, one ?? {text: '', look}); far = Math.max(far, column); last = Math.max(last, row); }
  };
  for (const t of tags(xml)) {
    const {name, attrs} = t, begins = !t.close;
    if (name === 'row' && begins) {
      row = Number(attr(attrs, 'r') ?? row + 2) - 1;
      column = -1;
      if (row >= MOST_ROWS) { cut = true; row = MOST_ROWS; line = undefined; continue; }
      const ht = attr(attrs, 'ht');
      if (ht !== undefined) { heights[row] = Math.round(Number(ht) * 4 / 3); set.add(row); }
      if (attr(attrs, 'hidden') && on(attrs, 'hidden')) { heights[row] = 0; set.add(row); }
      rows.set(row, line = new Map());
    } else if (name === 'c') {
      if (begins) {
        const ref = attr(attrs, 'r');
        column = ref ? place(ref)[1] : column + 1;
        cell = {type: attr(attrs, 't'), look: Number(attr(attrs, 's') ?? 0), said: ''};
        if (column >= MOST_COLUMNS) { cut = true; cell = null; }
      }
      if (t.close || t.empty) { keep(); cell = null; }
    } else if (cell && begins && name === 'v') cell.value = clear(t.text);
    else if (cell && begins && name === 'f') cell.formula = clear(t.text) || '…';
    else if (name === 'rPh') aside = begins && !t.empty;
    else if (cell && begins && name === 't' && !aside) cell.said += words(t.text);
    else if (name === 'col' && begins) {
      const from = Number(attr(attrs, 'min')) - 1, to = Math.min(Number(attr(attrs, 'max')) - 1, MOST_COLUMNS - 1), w = attr(attrs, 'width');
      given.push({from, to, wide: attr(attrs, 'hidden') && on(attrs, 'hidden') ? 0 : w === undefined ? usual : Math.round(Number(w) * 7)});
    } else if (name === 'sheetFormatPr' && begins) {
      const w = attr(attrs, 'defaultColWidth') ?? undefined, h = attr(attrs, 'defaultRowHeight');
      if (w) usual = Math.round(Number(w) * 7);
      if (h) high = Math.round(Number(h) * 4 / 3);
    } else if (name === 'mergeCell' && begins) {
      const [a, b] = (attr(attrs, 'ref') ?? '').split(':');
      if (a && b) { const [top, left] = place(a), [bottom, right] = place(b); if (top < MOST_ROWS && left < MOST_COLUMNS) { merges.push({top, left, bottom: Math.min(bottom, MOST_ROWS - 1), right: Math.min(right, MOST_COLUMNS - 1)}); last = Math.max(last, merges.at(-1)!.bottom); far = Math.max(far, merges.at(-1)!.right); } }
    } else if ((name === 'drawing' || name === 'legacyDrawingHF') && begins) drawn = true;
  }
  for (let k = 0; k <= far; k++) widths[k] = usual;
  for (const {from, to, wide} of given) for (let k = Math.max(0, from); k <= Math.min(to, far); k++) widths[k] = wide;
  const joined = new Set(merges.flatMap(m => (rows.get(m.top)?.has(m.left) ? [`${m.top} ${m.left}`] : [])));
  for (let k = 0; k <= last; k++) {
    if (set.has(k)) continue;
    // Programs that write such files leave it to Excel how high a row with several lines is.
    let lines = 1, size = 0;
    for (const [c, one] of rows.get(k) ?? []) {
      const look = looks[one.look];
      size = Math.max(size, look?.size ?? 0);
      if (look?.wrap && !joined.has(`${k} ${c}`)) lines = Math.max(lines, one.text.split('\n').reduce((n, part) => n + Math.max(1, Math.ceil(broad(part) * 7.4 * (look.size ?? 11) / 11 / Math.max(10, widths[c] - 8))), 0));
    }
    heights[k] = Math.max(high, Math.round((size || 11) * 1.75), lines > 1 ? Math.round(lines * (size || 11) * 1.75) : 0);
  }
  return {rows, looks, merges, heights, widths, drawn, open, cut};
}

// ---- the file

const join = (base: string, target: string) => { const all = target.startsWith('/') ? [] : base.split('/').slice(0, -1); for (const part of target.split('/')) { if (part === '..') all.pop(); else if (part && part !== '.') all.push(part); } return all.join('/'); };
function links(xml: string, base: string) {
  const all = new Map<string, {to: string; type: string}>();
  for (const t of tags(xml)) if (t.name === 'Relationship' && !t.close) all.set(attr(t.attrs, 'Id') ?? '', {to: join(base, attr(t.attrs, 'Target') ?? ''), type: (attr(t.attrs, 'Type') ?? '').split('/').at(-1)!});
  return all;
}
export async function openBook(data: ArrayBuffer | Uint8Array): Promise<Book> {
  const begin = new Uint8Array(data instanceof ArrayBuffer ? data : data.buffer, data instanceof ArrayBuffer ? 0 : data.byteOffset, 4);
  // What is locked is not a zip file any more, but one of the older kind.
  if (begin[0] === 0xd0 && begin[1] === 0xcf) throw new Error('文件已加密或格式较旧，请下载后查看');
  const zip = await JSZip.loadAsync(data);
  const text = async (path: string) => {
    const file = zip.file(path), size = (file as unknown as {_data?: {uncompressedSize?: number}} | null)?._data?.uncompressedSize ?? 0;
    if (size > MOST_XML) throw new Error(TOO_LARGE);
    return file ? file.async('string') : '';
  };
  const main = [...links(await text('_rels/.rels'), '').values()].find(l => l.type === 'officeDocument')?.to ?? 'xl/workbook.xml';
  const at = main.lastIndexOf('/') + 1, parts = links(await text(`${main.slice(0, at)}_rels/${main.slice(at)}.rels`), main), one = (type: string) => text([...parts.values()].find(l => l.type === type)?.to ?? '');
  const sheets: Array<{name: string; path: string}> = [];
  let epoch1904 = false;
  for (const t of tags(await text(main))) {
    if (t.close) continue;
    if (t.name === 'workbookPr') epoch1904 = attr(t.attrs, 'date1904') !== undefined && on(t.attrs, 'date1904');
    const part = t.name === 'sheet' ? parts.get(attr(t.attrs, 'id') ?? '') : undefined;
    if (part?.type === 'worksheet' && !/hidden/i.test(attr(t.attrs, 'state') ?? '')) sheets.push({name: attr(t.attrs, 'name') ?? '', path: part.to});
  }
  if (!sheets.length) throw new Error('无法显示该文件，请下载后查看');
  const [shared, look] = await Promise.all([one('sharedStrings').then(strings), Promise.all([one('styles'), one('theme')]).then(([s, t]) => styles(s, theme(t)))]);
  return {names: sheets.map(s => s.name), sheet: async n => read(await text(sheets[n].path), shared, look, epoch1904)};
}
