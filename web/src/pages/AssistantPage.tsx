import {useState} from 'react';
import {api} from '@/api';
import {useLoad} from '@/lib/load';
import {useFriends} from '@/sync/select';
import {useStore} from '@/sync/store';
import {editText, pickOne} from '@/ui/edit';
import {BotFace, Face} from '@/ui/Face';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Empty, Label, Page, Row, Tick, Toggle} from '@/ui/parts';
import {attempt, notify, openPopup, Popup, useBusy, useClose} from '@/ui/popups';

export interface OwnAssistant { enabled: boolean; bot_id: string | null; friends: string[] | null; status: string; able: string[] }

/** The Bot that talks to friends in my place. */
export function AssistantPage() {
  const {data, error, reload} = useLoad<OwnAssistant>('/me/assistant'), s = useStore();
  if (!data) return <Page title="留言助手" up="/me"><Pending of={{error, reload}} /></Page>;
  const save = async (what: Partial<OwnAssistant>) => {
    const {enabled, bot_id, friends, status} = {...data, ...what};
    await api('PUT', '/me/assistant', {enabled, bot_id, friends, status});
    await reload();
  };
  const own = s.bots[data.bot_id ?? ''], bot = own && !own.deleted ? own : undefined, fit = data.able.map(id => s.bots[id]).filter(Boolean);
  const pickBot = (more: Partial<OwnAssistant> = {}) => {
    if (!fit.length) { notify('暂无可用的 Bot'); return; }
    pickOne({title: 'Bot', value: bot?.id ?? null, inset: 54, list: fit.map(b => ({value: b.id, name: b.name, lead: <BotFace shape={b.shape} color={b.color} size={32} still />})), done: bot_id => attempt(save({...more, bot_id}))});
  };
  const switchTo = (enabled: boolean) => { if (enabled && !(bot && data.able.includes(bot.id))) pickBot({enabled}); else return attempt(save({enabled})); };
  const pickWho = () => pickOne({title: '使用权限', value: data.friends ? 'some' : 'all', again: 'some', list: [{value: 'all', name: '全部好友'}, {value: 'some', name: '指定好友'}],
    done: who => { if (who === 'all') return attempt(save({friends: null})); openPopup(<Which chosen={data.friends ?? []} save={friends => save({friends})} />); }});
  return (
    <Page title="留言助手" up="/me">
      <Card>
        <Row s t="启用" right={<Toggle on={data.enabled} label="启用" onChange={switchTo} />} />
        <Row s chev t="Bot" right={bot?.name ?? '未选择'} onClick={() => pickBot()} />
        <Row s chev t="使用权限" right={data.friends ? `${data.friends.length} 位好友` : '全部好友'} onClick={pickWho} />
      </Card>
      <Label>近况</Label>
      <Card><Row wrap s chev t={data.status || '未填写'} label="近况" onClick={() => editText({title: '近况', value: data.status, max: 200, lines: 4, empty: true, hint: '例如：本周出差，周日返回', note: '好友可见。', save: status => save({status})})} /></Card>
      <p className="dim px-3 pt-2 text-[13px]">好友可见。</p>
      <p className="dim px-3 pt-4 text-[13px]">仅支持对话，不能使用工具。对话计入你的额度。</p>
    </Page>
  );
}
function Which({chosen, save}: {chosen: string[]; save: (ids: string[]) => Promise<unknown>}) {
  const friends = useFriends(), close = useClose(), [picked, setPicked] = useState(() => chosen.filter(id => friends.some(f => f.id === id))), [busy, run] = useBusy();
  const go = () => void run(async () => { if (await attempt(save(picked))) close(); });
  return (
    <Popup title="指定好友" action={<Btn kind="main" disabled={busy || !picked.length} onClick={go}>完成</Btn>}>
      <div className="pb-2">{friends.map(f => <Row key={f.id} lead={<><Tick on={picked.includes(f.id)} /><Face id={f.id} size={40} still /></>} t={f.name} onClick={() => setPicked(picked.includes(f.id) ? picked.filter(id => id !== f.id) : [...picked, f.id])} />)}{friends.length ? null : <Empty>暂无好友</Empty>}</div>
    </Popup>
  );
}
