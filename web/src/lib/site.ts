import {create} from 'zustand';
import {api, SERVER_URL, SITE} from '@/api';

// The address other people and computers can open. On the server itself the pages are open at one that only works there: then the
// server says which one the others use.

const known = create<{address: string}>(() => ({address: SITE}));
const here = !SERVER_URL && typeof location !== 'undefined' && ['127.0.0.1', 'localhost', '[::1]'].includes(location.hostname);
export const refreshSite = async () => {
  if (here) await api<{address: string | null}>('GET', '/site').then(r => known.setState({address: r.address ?? SITE}), () => {});
};
void refreshSite();
export const useSite = () => known(s => s.address);
