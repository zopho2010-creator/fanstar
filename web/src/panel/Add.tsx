import {useState} from 'react';
import {Sparkles} from 'lucide-react';
import {api} from '@/api';
import {since} from '@/lib/time';
import type {Icon} from '@/protocol';
import {botsIn, homeOf, nameOf} from '@/sync/select';
import {setDraft, useStore, type Chat} from '@/sync/store';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Empty, Label, Row, Search, Sq} from '@/ui/parts';
import {attempt, notify, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {AppIcon} from './AppIcon';
import {useMyComponents} from './library';

/** Once plugins, now part of the chat's information. */
const GONE = ['c_about', 'c_files'];
export const addComponent = (chat: string, go: (to: string) => void) => { openPopup(<Add id={chat} go={go} />); };
function Add({id, go}: {id: string; go: (to: string) => void}) {
  const chat = useStore(s => homeOf(s, s.chats[id])), {items, own, ready, pending} = useMyComponents(), close = useClose(), [find, setFind] = useState(''), [busy, run] = useBusy();
  const there = Object.values(chat.placements).filter(p => !p.removed_at).map(p => p.component_id), gone = Object.values(chat.placements).filter(p => p.removed_at && !GONE.includes(p.component_id));
  const wanted = find.trim().toLocaleLowerCase(), fits = (x: Icon) => x.name.toLocaleLowerCase().includes(wanted);
  const place = (component_id: string, version?: number) => void run(async () => { if (await attempt(api('POST', `/chats/${id}/components`, {component_id, version}))) close(); });
  const back = (placement: string) => void run(async () => { if (await attempt(api('PATCH', `/placements/${placement}`, {removed: false}), '已恢复')) close(); });
  const add = (on: () => void) => <Btn size="sm" kind="soft" disabled={busy} onClick={on}>添加</Btn>;
  const part = (title: string, rows: React.ReactNode[]) => (rows.length ? <><Label>{title}</Label><Card inset={54}>{rows}</Card></> : null);
  const bots = own.filter(o => !there.includes(o.id) && fits(o) && (o.id !== 'c_status' || botsIn(chat).length > 0));
  return (
    <Popup title="添加插件">
      <div className="min-h-[44dvh] pb-2">
        <Search value={find} onChange={setFind} />
        {wanted ? null : <div className="pt-2.5"><Card inset={54}><Row s chev lead={<Sq icon={Sparkles} />} t="由 Bot 制作" onClick={() => { close(); askToMake(useStore.getState().chats[id], go); }} /></Card></div>}
        {part('我的插件', items.filter(fits).map(m => <Row s key={m.id} lead={<AppIcon of={m} />} t={m.name} sub={there.includes(m.id) ? '已添加。再次添加将创建独立内容' : ''} right={add(() => place(m.id, m.version))} />))}
        {part('内置', bots.map(o => <Row s wrap key={o.id} lead={<AppIcon of={o} />} t={o.name} right={add(() => place(o.id))} />))}
        {part('已移除的插件', gone.filter(fits).map(p => <Row s key={p.id} lead={<AppIcon of={p} />} t={p.name} sub={`由${since(p.removed_at!)}移除，内容保留中`} right={<Btn size="sm" disabled={busy} onClick={() => back(p.id)}>恢复</Btn>} />))}
        <Pending of={pending} />
        {ready && wanted && ![...items, ...bots, ...gone].some(fits) ? <Empty>无搜索结果</Empty> : null}
      </div>
    </Popup>
  );
}
/** A Bot here when there is one, else one of mine in its own chat. */
export function askToMake(chat: Chat | undefined, go: (to: string) => void, words = '帮我做一个插件：') {
  const s = useStore.getState(), here = chat ? botsIn(chat).filter(b => !b.archived) : [], bot = here.find(b => b.id === chat?.group?.coordinator_id) ?? here[0];
  const to = bot ? chat : Object.values(s.chats).filter(c => c.kind === 'direct' && !c.parent_id && Object.values(c.bots).some(b => s.bots[b.id] && !b.archived)).sort((a, b) => b.last_seq - a.last_seq)[0];
  if (!to) { notify('暂无 Bot，请先在通讯录中新建'); return; }
  setDraft(to.id, {text: `${bot && to.kind === 'group' ? `@${nameOf(s, bot.id, to)} ` : ''}${words}`});
  go(`/chat/${to.id}`);
}
