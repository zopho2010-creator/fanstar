import {apiUrl, clearToken, fetchCredentials, headers, isNativeApp} from '@/api';
import {renew} from '@/lib/fresh';
import type {News} from '@/protocol';
import {flushOutbox} from './outbox';
import {takeNews, useStore} from './store';

// Keeps the page up to date over one long response. Every (re)connection says which versions are held here and gets what is
// newer, so it makes no difference whether the page was away for a second or a week.

const SILENCE = 45_000;   // the gateway writes at least every 20 s
let stop: AbortController | null = null, heard = 0, wake: (() => void) | null = null;

/** What arrived together is laid in together: the first load of several hundred chats draws the page once. */
function take(list: News[]) {
  takeNews(list);
  if (list.some(n => n.type === 'signed_out')) { clearToken(); useStore.setState({signedOut: true}); }
  const ready = list.findLast(n => n.type === 'ready');
  if (ready) { useStore.setState(s => ({ready: true, online: true, lines: ready.lines ?? s.lines, motion: ready.motion ?? s.motion, speech: ready.speech ?? false})); void flushOutbox(); }
}

async function listen(signal: AbortSignal) {
  const s = useStore.getState();
  const have = {user: s.userRev, chats: Object.fromEntries(Object.values(s.chats).map(c => [c.id, c.rev]))};
  const response = await fetch(apiUrl('/stream'), {
    method: 'POST', credentials: fetchCredentials(), signal, headers: {...headers(), 'Content-Type': 'application/json'}, body: JSON.stringify(have),
  });
  if (response.status === 401) { clearToken(); useStore.setState({signedOut: true}); return; }
  if (response.status === 426) { if (isNativeApp() || !renew()) useStore.setState({outdated: true}); return; }
  if (!response.ok || !response.body) throw new Error(`stream ${response.status}`);
  const reader = response.body.pipeThrough(new TextDecoderStream()).getReader();
  let rest = '';
  for (;;) {
    const {done, value} = await reader.read();
    if (done) return;
    heard = Date.now();
    const blocks = (rest + value).split('\n\n');
    rest = blocks.pop()!;
    const news = blocks.filter(b => b.startsWith('data: ')).map(b => JSON.parse(b.slice(6)) as News);
    if (news.length) take(news);
  }
}

async function keepListening() {
  let tries = 0;
  const over = () => useStore.getState().signedOut || useStore.getState().outdated;
  while (!over()) {
    const turn = stop = new AbortController(), started = heard = Date.now();
    const watch = setInterval(() => { if (Date.now() - heard > SILENCE) turn.abort(); }, 5000);
    try { await listen(turn.signal); } catch { /* lost: try again */ }
    clearInterval(watch);
    if (over()) return;
    useStore.setState({online: false});
    tries = Date.now() - started > 10_000 ? 0 : tries + 1;
    const pause = Math.min(300 * 2 ** tries, 10_000) * (.5 + Math.random() / 2);
    await new Promise<void>(done => { wake = done; setTimeout(done, pause); });
  }
}

/** Back in sight or back on the network: do not wait for a timer to notice that the connection died while asleep. */
function check() {
  if (document.visibilityState !== 'visible') return;
  wake?.();
  void flushOutbox();
  if (Date.now() - heard > 25_000) stop?.abort();
}

let running = false;
export function startSync() {
  if (running) return;
  running = true;
  document.addEventListener('visibilitychange', check);
  addEventListener('online', check);
  void keepListening();
}
