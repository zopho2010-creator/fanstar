export interface Callable { id: string; name: string }
/** `name` as I know them, which may be a remark of mine; `said` as everybody does. */
export interface Known extends Callable { said: string }
/** Under both names somebody is recognized. */
export const byBoth = (people: Known[]): Callable[] => people.flatMap(({id, name, said}) => (name === said ? [{id, name}] : [{id, name}, {id, name: said}]));
/** Before others read it, a remark of mine becomes the name everybody knows. */
export const aloud = (text: string, people: Known[]) => piecesOf(text, byBoth(people), false).map(p => { const who = people.find(k => k.id === p.who); return who && p.text === `@${who.name}` ? `@${who.said}` : p.text; }).join('');
/** Whom one call reaches: every person, or every Bot. Written by hand, the space and capitals do not matter; 全体成员 is what the first one used to be called. */
export const EVERYONE = {all: {name: '所有人', written: '所有人|全体成员'}, bots: {name: '所有 Bot', written: '所有\\s*[Bb][Oo][Tt]'}};
const written = ({id, name}: Callable) => (Object.hasOwn(EVERYONE, id) ? EVERYONE[id as keyof typeof EVERYONE].written : name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
/** How somebody is called in a text, as the source of a RegExp; longest names first, so 小红 is not taken for 小红花. */
export const callsOf = (people: Callable[]) => people.toSorted((a, b) => b.name.length - a.name.length).map(p => ({id: p.id, call: `@(?:${written(p)})`}));

/** Who is called in a text. */
export function calledIn(text: string, people: Callable[]): string[] {
  let rest = text;
  return [...new Set(callsOf(people)
    .filter(({call}) => {
      const without = rest.replace(new RegExp(call, 'g'), ' '), found = without !== rest;
      rest = without;
      return found;
    })
    .map(p => p.id))];
}

/** Whom the list offers for what was typed behind an @. */
export function offered<T extends Callable & {said?: string}>(people: T[], find: string): T[] {
  const plain = (t: string) => t.toLocaleLowerCase().replace(/\s/g, '');
  return people.filter(p => plain(p.name).includes(plain(find)) || plain(p.said ?? '').includes(plain(find)));
}

/** A part of a text: somebody who is called (`who`), a command for the Bot called last before it (`command`), a link, or plain words. */
export interface Piece { text: string; from: number; who?: string; command?: string; of?: string; link?: boolean }
const LINK = 'https?://[^\\s<>"“”，。；、）]+';
/** Whoever is asked for a command has to know it; that is up to who shows it. Only the first word of a message can be one, or the first behind the calls. */
export function piecesOf(text: string, people: Callable[], links = true): Piece[] {
  const calls = callsOf(people), whose = (piece: string) => calls.find(c => new RegExp(`^${c.call}$`).test(piece))?.id;
  const any = calls.map(c => c.call).join('|'), slash = new RegExp(`^\\s*(?:(?:${any || '(?!)'})\\s*)*(/[\\p{L}\\p{N}][^\\s/]*)(?=\\s|$)`, 'u').exec(text), at = slash ? slash[0].length - slash[1].length : -1;
  const found = [any, links && LINK].filter(Boolean).join('|'), out: Piece[] = [];
  let from = 0, of: string | undefined;
  const add = (part: string) => { if (found) part.split(new RegExp(`(${found})`)).forEach(put); else put(part, 0); };
  const put = (part: string, k: number) => {
    const who = k % 2 && part.startsWith('@') ? whose(part) : undefined;
    if (part) out.push({text: part, from, ...(who ? {who} : k % 2 ? {link: true} : {})});
    if (who) of = who;
    from += part.length;
  };
  if (!slash) { add(text); return out; }
  add(text.slice(0, at));
  out.push({text: slash[1], from, command: slash[1].slice(1), ...(of ? {of} : {})});
  from += slash[1].length;
  add(text.slice(from));
  return out;
}
/** One character was taken out of a name or a command: all of it goes. */
export function cutWhole(old: string, now: string, caret: number, chips: Piece[]) {
  if (old.length !== now.length + 1 || old.slice(0, caret) + old.slice(caret + 1) !== now) return undefined;
  const chip = chips.find(c => c.from <= caret && caret < c.from + c.text.length);
  return chip && {text: old.slice(0, chip.from) + old.slice(chip.from + chip.text.length), caret: chip.from};
}
