import {useLocation, useNavigate} from 'react-router-dom';
import {Monitor, Plus} from 'lucide-react';
import {when} from '@/lib/time';
import type {Awake, Machine, SharedMachine} from '@/protocol';
import {nameOf, useMyBots, useMyMachines, useSharedMachines} from '@/sync/select';
import {useStore} from '@/sync/store';
import {api} from '@/api';
import {Fragment} from 'react';
import {Btn, Ic, Row, Sec, Sq, Toggle} from '@/ui/parts';
import {pickOne} from '@/ui/edit';
import {ask, attempt, useBusy} from '@/ui/popups';
import {useHere} from './here';

export const Online = ({m}: {m: Machine | SharedMachine}) => (m.online ? <span className="good">在线</span> : <>{'last_seen_at' in m && m.last_seen_at ? `${when(m.last_seen_at)} 离线` : '离线'}</>);
const hasAccountIssue = (m: Machine) => m.harnesses.some(h => h.state === 'signed_out' || (h.accounts ?? []).some(a => a.state === 'signed_out' || Boolean(a.link)));

/** The one this window runs on comes first, whether it has been added or not. */
export function MachineRows({chev}: {chev?: boolean}) {
  const here = useHere(), bots = useMyBots(), {pathname} = useLocation(), list = [...useMyMachines()].sort((a, b) => Number(b.id === here.id) - Number(a.id === here.id));
  return (
    <>
      {here.state === 'free' ? <Row lead={<Sq icon={Monitor} />} t={here.name} sub={`这台电脑，${here.note}`} right={<Btn kind="main" size="sm" disabled={here.busy} onClick={here.add}>{here.busy ? '正在添加' : '添加'}</Btn>} /> : null}
      {here.state === 'other' ? <Row lead={<Sq icon={Monitor} />} t={here.name} sub="这台电脑，已由其他账户添加" /> : null}
      {list.map(m => {
        const n = bots.filter(b => b.machine_id === m.id).length, to = `/me/machines/${m.id}`;
        return <Fragment key={m.id}><Row chev={chev} to={to} on={!chev && pathname.startsWith(to)} lead={<Sq icon={Monitor} />} t={m.name}
          sub={<>{m.online && hasAccountIssue(m) ? <span className="warn">有账户未登录</span> : <Online m={m} />}{m.id === here.id ? '，这台电脑' : ''}{n ? `，${n} 个 Bot` : ''}</>} /><Settings m={m} /></Fragment>;
      })}
    </>
  );
}
const AWAKE: Array<{value: Awake; name: string; sub: string}> = [
  {value: 'off', name: '关闭', sub: '按电脑自己的电源设置'}, {value: 'work', name: 'Bot 工作时', sub: '做完后恢复'}, {value: 'always', name: '始终', sub: '接通电源时一直在线'},
];
/** Of this computer alone, below its row. What only Windows can do is not offered elsewhere. */
function Settings({m}: {m: Machine}) {
  const [busy, run] = useBusy(), awake = m.awake ?? 'work', save = (change: Partial<Machine>) => attempt(api('PATCH', `/machines/${m.id}`, change));
  const dark = async () => { if (await ask({title: `关闭 ${m.name} 的屏幕？`, body: '电脑照常运行，Bot 继续工作。动一下鼠标或按任意键，屏幕会重新亮起。', yes: '关闭屏幕', danger: false})) void run(() => attempt(api('POST', `/machines/${m.id}/ask`, {op: 'screen.off'}))); };
  return (
    <div className="kids">
      <Row t="自动更新" right={<Toggle on={m.auto_update !== false} label={`${m.name}自动更新`} onChange={auto_update => save({auto_update})} />} />
      {/^win/i.test(m.platform) ? <Row chev t="防止睡眠" label={`${m.name}防止睡眠`} right={AWAKE.find(x => x.value === awake)?.name}
        onClick={() => pickOne({title: `${m.name} 防止睡眠`, value: awake, list: AWAKE, note: '合上盖子时，仍按电脑自己的电源设置。', done: next => save({awake: next})})} /> : null}
      {m.online && m.screen ? <Row t="屏幕" right={<Btn size="sm" disabled={busy} aria-label={`关闭 ${m.name} 的屏幕`} onClick={() => void dark()}>关闭</Btn>} /> : null}
    </div>
  );
}
/** Those of friends, apart from my own. */
export function SharedRows({chev}: {chev?: boolean}) {
  const s = useStore(), shared = useSharedMachines(), {pathname} = useLocation();
  return (
    <>
      {shared.length ? <Sec>好友分享的</Sec> : null}
      {shared.map(m => <Row chev={chev} key={m.id} to={`/me/machines/${m.id}`} on={!chev && pathname.startsWith(`/me/machines/${m.id}`)} lead={<Sq icon={Monitor} />} t={m.name} sub={<><Online m={m} />，{nameOf(s, m.owner_id)}</>} />)}
    </>
  );
}
/** On computers, beside the one that is open. */
export function MachineList() {
  const go = useNavigate();
  return (
    <>
      <header className="top"><h1 className="big">电脑</h1><Ic icon={Plus} label="添加电脑" onClick={() => go('/me/machines/new')} /></header>
      <div className="list scrolls"><MachineRows /><SharedRows /></div>
    </>
  );
}
