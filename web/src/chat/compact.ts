import {api} from '@/api';
import type {Message} from '@/protocol';
import type {Chat} from '@/sync/store';
import {tokensText} from '@/sync/select';
import {editNumber, pickOne} from '@/ui/edit';
import {attempt, notify} from '@/ui/popups';

/** What was said is kept, the details of what it did go. A private chat tells it by itself, with the way back. */
export async function compact(chat: Chat, bot: string) {
  if (await attempt(api('POST', `/chats/${chat.id}/bots/${bot}/compact`)) && chat.kind === 'group') notify('上下文已压缩', {tone: 'good'});
}
/** Only the last time, done by hand, and as long as nothing was said since. */
export function undoOf(chat: Chat, message: Message): (() => void) | undefined {
  const part = message.parts[0], slot = Object.values(chat.slots)[0];
  if (part?.kind !== 'event' || part.event !== 'compacted' || part.by === slot?.bot_id || !slot?.fresh || !slot.goes_on || !slot.previous_id || message.id !== chat.messages.findLast(m => m.parts[0]?.kind === 'event' && ['compacted', 'compact_undone'].includes(m.parts[0].event))?.id) return undefined;
  return () => void attempt(api('PUT', `/chats/${chat.id}/bots/${slot.bot_id}/session`, {id: slot.previous_id}));
}

/** More than this part, and the next answer might not fit: then it is always made shorter. */
const FULLEST = .95, LEAST = 50, FULL = '接近上限时', ITSELF = '由程序决定';
/** `size`: how much the model can hold, if that is known. `itself`: the program does it by its own rules as long as nobody chose anything. */
export const limitText = (limit: number | null | undefined, size?: number, itself?: boolean) => (limit == null && itself ? ITSELF : limit && !(size && limit >= size * FULLEST) ? `用到 ${tokensText(limit)} 时` : FULL);
/** `usual`: what holds where nothing is chosen; without it this is the choice of the Bot itself. */
export function pickLimit({value, size, usual, itself, save}: {value: number | null | undefined; size?: number; usual?: number | null; itself?: boolean; save: (limit: number | null) => Promise<unknown>}) {
  const most = size ? Math.floor(size * FULLEST / 1000) : undefined, few = [100, 200, 300, 500].filter(k => !most || k < most).map(k => k * 1000);
  const own = value && !few.includes(value) ? value : 0;
  // `null` follows the default, 0 is as full as can be: the same where there is no other default.
  const other = Boolean(usual || (itself && usual == null)), now = value == null || (!value && !other) ? 'usual' : own ? 'own' : String(value);
  pickOne({
    title: '自动压缩', value: now,
    list: [...few.map(n => ({value: String(n), name: tokensText(n)})), {value: 'own', name: '其他数值', sub: own ? tokensText(own) : undefined},
      ...(other ? [{value: '0', name: FULL}] : []), {value: 'usual', name: `${limitText(usual, size, itself)}（默认）`}],
    again: 'own',
    done: next => (next === 'own'
      ? editNumber({title: '自动压缩', value: own ? own / 1000 : null, unit: 'K', least: LEAST, most, note: most && size ? `${LEAST} 到 ${most}，模型上限 ${tokensText(size)}` : `不小于 ${LEAST}`, save: k => save(k * 1000)})
      : save(next === 'usual' ? null : Number(next))),
  });
}
