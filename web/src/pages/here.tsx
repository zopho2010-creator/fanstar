import {useState} from 'react';
import {useNavigate} from 'react-router-dom';
import {Monitor, X} from 'lucide-react';
import {api} from '@/api';
import {askForCode, inClient, useThisComputer, whenPaired} from '@/lib/client';
import {useMyBots, useMyMachines} from '@/sync/select';
import {useStore} from '@/sync/store';
import {Btn, Ic, Sq} from '@/ui/parts';
import {notify, useBusy} from '@/ui/popups';
import {addedPath} from './start/guide';

// Adding a computer: it takes the place of the one it was, or is a new one.

/** What a computer that asks to be added says. `machine_id`: the server knows it, it is that one of mine. */
export interface Found { name: string; platform: string; ip?: string; machine_id?: string | null }

/** Which of mine it takes the place of: the one the server knows it to be, or one of the same name from before computers were recognised. */
export function useOld({name, machine_id}: Pick<Found, 'name' | 'machine_id'>) {
  const machines = useMyMachines(), bots = useMyBots(), same = machines.filter(m => !m.online && !m.known && m.name.toLowerCase() === name.toLowerCase());
  const old = machines.find(m => m.id === machine_id) ?? (same.length === 1 ? same[0] : undefined), count = (id?: string) => bots.filter(b => b.machine_id === id).length, n = count(old?.id);
  return {old, count, note: n ? `沿用 ${n} 个 Bot` : ''};
}

/** The computer this window runs on. `state` is empty outside the client, and until it has said what it knows. */
export function useHere() {
  const {name, paired, id} = useThisComputer(), machines = useMyMachines(), {old, count, note} = useOld({name}), go = useNavigate(), [busy, run] = useBusy();
  const mine = machines.find(m => m.id === id), state = !inClient || !name ? '' : !paired ? 'free' : mine ? 'mine' : id ? 'other' : '';
  const add = () => void run(async () => {
    try {
      const code = await askForCode();
      if (!code) return;   // it belongs to somebody already
      const known = (await api<Found>('GET', `/pairings/${code}`)).machine_id;
      const made = await api<{id: string}>('POST', `/pairings/${code}`, {name, machine_id: known ?? old?.id});
      await whenPaired();
      notify('已添加这台电脑', {tone: 'good'});
      // Without a Bot there is one more thing to do, and that is there.
      if (!count(made.id)) go(addedPath(useStore.getState(), made.id));
    } catch (error) { notify(error instanceof Error && error.message ? error.message : '操作失败，请重试', {tone: 'danger'}); }
  });
  return {name, id, state, add, busy, note: old ? note : ''};
}

const HIDDEN = 'fan.here.hidden';
/** On top of the chats, until it is added or put away. */
export function AddHere() {
  const {state, add, busy, note} = useHere(), [hidden, setHidden] = useState(() => localStorage.getItem(HIDDEN) === '1');
  if (state !== 'free' || hidden) return null;
  return (
    <div className="addhere">
      <Sq icon={Monitor} /><span className="rm"><span className="t">添加这台电脑</span><span className="sub">{note}</span></span>
      <Btn kind="main" size="sm" disabled={busy} onClick={add}>{busy ? '正在添加' : '添加'}</Btn>
      <Ic icon={X} label="不再提示" onClick={() => { localStorage.setItem(HIDDEN, '1'); setHidden(true); }} />
    </div>
  );
}
