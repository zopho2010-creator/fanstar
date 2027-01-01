import {api, ApiError, randomId} from '@/api';
import {unsaved} from '@/lib/fresh';
import type {FilePart, Quote} from '@/protocol';
import {notify} from '@/ui/popups';
import {setDraft, useStore, type Outgoing} from './store';

// A message is shown at once and sent in order. A lost connection keeps it here and it goes out later under the same client_id,
// so it can never appear twice. When it is refused it returns to the message box.

const busy = new Set<string>(), tries = new Map<string, number>(), again = new Map<string, number>();
/** One request can be lost while the stream lives on, so waiting for the next connection is not enough. */
function later(chat: string) {
  const n = tries.get(chat) ?? 0;
  tries.set(chat, n + 1);
  clearTimeout(again.get(chat));
  again.set(chat, window.setTimeout(() => void flush(chat), Math.min(1000 * 2 ** n, 15_000)));
}

export function send(message: Omit<Outgoing, 'client_id' | 'at'>) {
  useStore.setState(s => ({outbox: [...s.outbox, {...message, client_id: randomId(), at: Date.now()}]}));
  void flush(message.chat);
}

unsaved.add(() => useStore.getState().outbox.some(o => o.doing));
/** It has its place among the messages at once and goes out as soon as `make` is through; others do not wait for it. When that fails it is taken away again. */
export async function sendMade({chat, quote}: {chat: string; quote?: Quote}, doing: string, make: () => Promise<{text?: string; files?: FilePart[]}>) {
  const client_id = randomId(), change = (how: (o: Outgoing) => Outgoing[]) => useStore.setState(s => ({outbox: s.outbox.flatMap(o => (o.client_id === client_id ? how(o) : [o]))}));
  useStore.setState(s => ({outbox: [...s.outbox, {client_id, chat, quote, doing, at: Date.now(), text: '', files: [], mentions: []}]}));
  try {
    const made = await make();
    change(o => [{...o, ...made, doing: undefined}]);
  } catch (error) { change(() => []); throw error; }
  void flush(chat);
}

export async function flushOutbox() {
  await Promise.all([...new Set(useStore.getState().outbox.map(o => o.chat))].map(flush));
}

async function flush(chat: string) {
  if (busy.has(chat)) return;
  busy.add(chat);
  const sent = new Set<string>();
  try {
    for (;;) {
      const next = useStore.getState().outbox.find(o => o.chat === chat && !o.doing && !sent.has(o.client_id));
      if (!next) return;
      try {
        const {seq} = await api<{seq: number}>('POST', `/chats/${chat}/messages`, {
          client_id: next.client_id, text: next.text, files: next.files.map(f => f.id), mentions: next.mentions, reply_to: next.quote?.id, now: next.now,
        });
        sent.add(next.client_id);
        tries.delete(chat);
        // It leaves the outbox when it comes back with the stream; this is for one that had already come back.
        if ((useStore.getState().chats[chat]?.last_seq ?? 0) >= seq) useStore.setState(s => ({outbox: s.outbox.filter(o => o.client_id !== next.client_id)}));
      } catch (error) {
        if (!(error instanceof ApiError) || error.lost) {
          useStore.setState(s => ({outbox: s.outbox.map(o => (o.client_id === next.client_id ? {...o, held: true} : o))}));
          return later(chat);
        }
        useStore.setState(s => ({outbox: s.outbox.filter(o => o.client_id !== next.client_id)}));
        const draft = useStore.getState().drafts[chat];
        setDraft(chat, {text: [next.text, draft?.text].filter(Boolean).join('\n'), quote: draft?.quote ?? next.quote, files: [...draft?.files ?? [], ...next.files.map(done => ({key: done.id, name: done.name, size: done.size, at: next.at, done}))]});
        notify(error.message, {tone: 'danger'});
      }
    }
  } finally { busy.delete(chat); }
}
