import {create} from 'zustand';

// This page inside the client for Windows (desktop/), which leaves a mailbox in the window and answers through `fanComputer`.
declare global { interface Window { ipc?: {postMessage(text: string): void}; fanComputer?: (now: ThisComputer) => void } }

export const inClient = typeof window !== 'undefined' && Boolean(window.ipc);
/** A browser on Windows, where the client can be installed right away. */
export const onWindows = typeof navigator !== 'undefined' && /Windows NT/.test(navigator.userAgent) && !inClient;

/** The computer this window runs on. `id`: which of its owner's it is, once it has been connected. Everywhere else `name` stays empty. */
export interface ThisComputer { name: string; paired: boolean; id: string | null; code: string | null; wrong: string }
export const useThisComputer = create<ThisComputer>(() => ({name: '', paired: false, id: null, code: null, wrong: ''}));

const tell = (what: 'computer' | 'connect' | 'other' | 'enlarge') => window.ipc?.postMessage(JSON.stringify({do: what}));
if (inClient) {
  window.fanComputer = now => useThisComputer.setState(now);
  tell('computer');
}
export const otherServer = () => tell('other');
/** The first steps are done in a small window. */
export const enlarge = () => tell('enlarge');

/** Waits until the client says something that settles it. */
const heard = <T>(settled: (now: ThisComputer) => T | undefined, seconds: number, late: string) => new Promise<T>((done, fail) => {
  const over = (end: () => void) => { stop(); clearTimeout(timer); end(); };
  const stop = useThisComputer.subscribe(now => {
    const got = settled(now);
    if (got !== undefined) over(() => done(got)); else if (now.wrong) over(() => fail(new Error(now.wrong)));
  });
  const timer = setTimeout(() => over(() => fail(new Error(late))), seconds * 1000);
});
/** The computer asks the server for a code, which whoever is signed in here hands back as its owner. */
export function askForCode() {
  const code = heard(now => (now.paired ? '' : now.code ?? undefined), 30, '电脑没有响应，请重试');
  tell('connect');
  return code;
}
export const whenPaired = () => (useThisComputer.getState().paired ? Promise.resolve(true) : heard(now => now.paired || undefined, 30, '电脑没有响应，请重试'));
