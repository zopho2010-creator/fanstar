import type {Message, Run, RunPart} from '@/protocol';
import {active, silent} from '@/sync/select';
import type {Chat, Outgoing} from '@/sync/store';

// A chat as a list of rows. A reply of a Bot is one row, whether it is still being written or long done.

export interface Reply { run: Run; parts: RunPart[] | undefined; from: number; to: number; last: boolean }
export type TalkRow =
  | {kind: 'message'; key: string; message: Message; next: boolean; end: boolean; reply?: Reply; waits: boolean}
  | {kind: 'out'; key: string; out: Outgoing}
  | {kind: 'time'; key: string; at: number}
  | {kind: 'cut'; key: string; text: string}
  | {kind: 'pass'; key: string; from: string; to: string[]; summary: boolean}
  | {kind: 'held'; key: string; root: string; next: string[]}
  | {kind: 'paused'; key: string; bot: string; n: number}
  | {kind: 'late'; key: string; by: string; n: number; since: number};

const PAUSE = 10 * 60_000;
/** Everyone speaks in bubbles; only what fan itself says does not. */
export const bubbles = (message: Message) => message.sender_kind !== 'system';

export function rowsOf(chat: Chat, outbox: Outgoing[], me: string): TalkRow[] {
  const replies = new Map<string, Reply>(), sessions = new Map<string, string>(), onward = new Set<string>(), waiting = new Set<string>(), passed = new Map<string, TalkRow & {kind: 'pass'}>();
  for (const x of [...Object.values(chat.runs), ...Object.values(chat.dues), ...Object.values(chat.slots)]) if (x.goes_on) onward.add(x.session_id);
  // While it comes to its halt its own message says so.
  const working = new Set(Object.values(chat.runs).filter(active).map(r => r.bot_id));
  for (const run of Object.values(chat.runs)) {
    (run.replies ?? []).forEach((r, k, all) => {
      replies.set(r.message_id, {run, parts: chat.parts[run.id], from: r.from_pos, to: all[k + 1]?.from_pos ?? Infinity, last: k === all.length - 1});
      sessions.set(r.message_id, run.session_id);
    });
  }
  const held = new Map<string, Set<string>>(), left = new Map<string, number>(), late = new Map<string, Set<string>>();
  for (const due of Object.values(chat.dues)) {
    if (due.dropped) continue;
    if (due.via === 'user') sessions.set(due.message_id, due.session_id);
    else if (due.turn === 0 && due.from_bot) {
      const row = passed.get(due.message_id) ?? {kind: 'pass' as const, key: `pass ${due.message_id}`, from: due.from_bot, to: [], summary: due.via === 'summary'};
      row.to.push(due.bot_id);
      passed.set(due.message_id, row);
    }
    if (due.run_id) continue;
    const round = chat.rounds[due.root_id];
    if (round && due.hop > round.allowed) held.set(due.root_id, (held.get(due.root_id) ?? new Set()).add(due.bot_id));
    else if (due.late) late.set(due.requested_by, (late.get(due.requested_by) ?? new Set()).add(due.message_id));
    else {
      if (due.via === 'user') waiting.add(due.message_id);
      if (chat.slots[due.bot_id]?.paused && !working.has(due.bot_id)) left.set(due.bot_id, (left.get(due.bot_id) ?? 0) + 1);
    }
  }

  // What waited too long for the computer stands below the last of these messages, one row for each person who asked.
  const lateAt = new Map<string, TalkRow & {kind: 'late'}>();
  for (const [by, ids] of late) {
    const asked = chat.messages.filter(m => ids.has(m.id)), last = asked.at(-1);
    if (last) lateAt.set(`${last.id} ${by}`, {kind: 'late', key: `late ${by}`, by, n: ids.size, since: asked[0].created_at});
  }

  const rows: TalkRow[] = [], direct = chat.kind === 'direct', seen = new Set<string>();
  let before: Message | undefined, session: string | undefined;
  // Only where someone began anew or went back to something earlier; else it is one long chat.
  const cut = (now: string | undefined, key: string) => {
    if (!direct || !now || now === session) return;
    if (session && !onward.has(now)) rows.push({kind: 'cut', key: `cut ${key}`, text: seen.has(now) ? '继续之前的内容' : '重新开始'});
    session = now;
    seen.add(now);
  };
  const messages = chat.messages.filter(m => !silent(m));
  messages.forEach((message, k) => {
    cut(sessions.get(message.id), message.id);
    const apart = !before || message.created_at - before.created_at > PAUSE;
    if (apart) rows.push({kind: 'time', key: `time ${message.id}`, at: message.created_at});
    const same = (other: Message | undefined) => Boolean(other && bubbles(other) && bubbles(message) && other.sender_id === message.sender_id && !other.recalled && !message.recalled);
    const after = messages[k + 1];
    rows.push({
      kind: 'message', key: message.id, message, reply: replies.get(message.id), waits: waiting.has(message.id),
      next: !apart && rows.at(-1)?.kind === 'message' && same(before), end: !(same(after) && after.created_at - message.created_at <= PAUSE),
    });
    const pass = passed.get(message.id);
    if (pass) rows.push(pass);
    for (const by of late.keys()) { const row = lateAt.get(`${message.id} ${by}`); if (row) rows.push(row); }
    before = message;
  });
  for (const out of outbox) if (out.chat === chat.id && !chat.messages.some(m => m.client_id === out.client_id && m.sender_id === me)) rows.push({kind: 'out', key: out.client_id, out});
  // Cleared, and nothing said since.
  const slot = direct ? Object.values(chat.slots)[0] : undefined;
  if (slot && chat.messages.length) cut(slot.session_id, 'now');
  for (const [root, next] of held) rows.push({kind: 'held', key: `held ${root}`, root, next: [...next]});
  // One that could not answer offers to try again at its message, which is the same.
  const failed = (bot: string) => Object.values(chat.runs).filter(r => r.bot_id === bot).reduce<Run | undefined>((a, b) => (a && a.created_at > b.created_at ? a : b), undefined)?.state === 'failed';
  for (const [bot, n] of left) if (!failed(bot)) rows.push({kind: 'paused', key: `paused ${bot}`, bot, n});
  return rows;
}

/** The pieces of one reply in the order they came. */
export const partsOf = (reply: Reply) => (reply.parts ?? []).filter(p => p.pos >= reply.from && p.pos < reply.to);

/** A heading, also one that is only a bold line, a list, a table, code, a formula, a quotation. */
const RICH = /```|~~~|\$\$|\\\[|^ {0,3}(#{1,6} |>|[-*+] |\d+[.)] |\||<|\*\*[^*\n]+\*\*[:：]?[ \t]*$)|^( {4}|\t)/m;
const MOST = 4, SHORT = 80, IN_ALL = 200;
/** Small talk: a few short sentences, none of which leads to the next. Only that is said in several bubbles, like a person does. */
export function chatty(text: string) {
  const said = text.trim(), pieces = said.split(BLANK);
  return said.length <= IN_ALL && pieces.length <= MOST && !RICH.test(said) && pieces.every((p, k) => p.length <= SHORT && !(k < pieces.length - 1 && /[:：]$/.test(p.trim())));
}
const BLANK = /\n[ \t]*\n+/;
/** One reply as the messages to show. An answer is one message, whole; it is never cut in the middle. */
export const sayings = (text: string) => (chatty(text) ? text.trim().split(BLANK) : [text.trim()]).filter(Boolean);
