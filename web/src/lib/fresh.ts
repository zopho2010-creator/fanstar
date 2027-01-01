// A page that is older than the server: it is loaded anew once by itself, and never in a circle.

const TRIED = 'fan-fresh', AGAIN = 5 * 60_000;
/** What a reload would lose. Whoever holds such a thing adds how to ask for it. */
export const unsaved = new Set<() => boolean>();

/** Loads the page anew, unless that was just done. False: somebody has to do something. */
export function renew(): boolean {
  try {
    if (Date.now() - Number(sessionStorage.getItem(TRIED)) < AGAIN) return false;
    sessionStorage.setItem(TRIED, String(Date.now()));
  } catch { return false; }
  location.reload();
  return true;
}

/** A part of the page could not be loaded: gone with an update, or only the connection is. */
export const isMissing = (error: unknown) => /dynamically imported module|importing a module script|preload css|module script failed/i.test(String((error as Error | null)?.message));

/** Does the server give out another page than this one? */
export async function isOld(): Promise<boolean> {
  const mine = document.querySelector<HTMLScriptElement>('script[type=module][src]')?.getAttribute('src');
  if (!mine) return false;
  try {
    const answer = await fetch('/', {cache: 'no-store'}), page = answer.ok ? await answer.text() : '';
    return page.includes('id="root"') && !page.includes(mine);
  } catch { return false; }
}
/** Which page this is, for whoever has to find out what went wrong: the mark in the name of its script. */
export const pageVersion = () => /-([\w-]{6,})\.js/.exec(document.querySelector('script[type=module][src]')?.getAttribute('src') ?? '')?.[1];
