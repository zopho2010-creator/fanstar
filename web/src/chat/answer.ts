import type {RunPart} from '@/protocol';
import {ownTool} from '@/sync/deeds';

// What of a reply is the answer, and what was only said on the way to it. It goes by the order of things alone, so it holds for every
// Harness: a short remark after which the work went on is about the work. `gateway/src/collab/answer.rs` fills a finished message by
// the same rule, so nothing jumps when it is done; both are held to `tests/answers.json`.

export interface Remark { pos: number; text: string }
export interface Told { answer: string; remarks: Remark[] }

/** More than this is never only a remark: whoever explains something at length wants it read. */
const REMARK = 200;
/** The work goes on with this. What a sub-agent does, what ends in the background and fan's own tools do not count. */
const works = ({body}: RunPart) => body.kind === 'step' && body.tool !== 'background' && !body.parent && !ownTool(body);

/** Somebody is called: they have to see what for. An address, a path or code calls nobody. */
const calls = (text: string) => /(^|[^\w`/"'(<.])@/.test(text);

/** While it is `live` nobody knows whether a short one after a step was the last: until then it is a remark too. */
export function told(parts: RunPart[], live = false): Told {
  const said: Remark[] = [];
  let on = false, joined = false, worked = false;
  for (const part of parts) {
    if (part.body.kind !== 'text') {
      if (works(part)) { on = false; worked = true; }
      joined = false;
      continue;
    }
    const last = said.at(-1), {text} = part.body;
    if (!on || !last) said.push({pos: part.pos, text});
    // Said after something was looked up: a paragraph of its own.
    else last.text = joined ? last.text + text : `${last.text.trimEnd()}\n\n${text.replace(/^\n+/, '')}`;
    on = joined = true;
  }
  const all = said.map(s => ({...s, text: s.text.trim()})).filter(s => s.text), end = live && worked ? undefined : all.at(-1);
  const kept = (s: Remark) => s === end || [...s.text].length > REMARK || calls(s.text);
  return {answer: all.filter(kept).map(s => s.text).join('\n\n'), remarks: all.filter(s => !kept(s))};
}
