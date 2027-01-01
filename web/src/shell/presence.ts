import {useEffect} from 'react';
import {api, randomId} from '@/api';
import {useUnread} from '@/sync/select';

const page = randomId();
/** The gateway sends no notification while one of my pages is in sight. The number of new messages stands in the title. */
export function usePresence(path: string) {
  const unread = useUnread();
  useEffect(() => { document.title = unread ? `(${unread}) 繁星` : '繁星'; }, [unread]);
  useEffect(() => {
    const tell = () => { void api('POST', '/presence', {page, visible: document.visibilityState === 'visible'}).catch(() => {}); };
    tell();
    const timer = setInterval(() => { if (document.visibilityState === 'visible') tell(); }, 30_000);
    document.addEventListener('visibilitychange', tell);
    return () => { clearInterval(timer); document.removeEventListener('visibilitychange', tell); };
  }, []);
  // What is being looked at needs no notification any more.
  useEffect(() => {
    const clear = () => {
      if (document.visibilityState !== 'visible') return;
      void navigator.serviceWorker?.getRegistration().then(r => r?.getNotifications()).then(list => list?.forEach(n => { if (n.data?.open === path) n.close(); })).catch(() => {});
    };
    clear();
    document.addEventListener('visibilitychange', clear);
    return () => document.removeEventListener('visibilitychange', clear);
  }, [path]);
}
