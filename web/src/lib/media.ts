import {useSyncExternalStore} from 'react';

/** Whether a media query holds now, and again whenever that changes. */
function media(query: string) {
  const list = typeof matchMedia === 'function' ? matchMedia(query) : null;
  const watch = (told: () => void) => { list?.addEventListener('change', told); return () => list?.removeEventListener('change', told); };
  return () => useSyncExternalStore(watch, () => list?.matches ?? true, () => true);
}
/** The list of chats stands beside the chat: on computers, on unfolded phones and on phones held sideways. The same width as in app.css. */
export const useIsDesktop = media('(min-width: 660px)');
/** Room for the entries (64), the list (292), the chat and the plugins (360 each, as a phone, and 16 around them). Without it they open as a page. */
export const useHasSide = media('(min-width: 1092px)');
