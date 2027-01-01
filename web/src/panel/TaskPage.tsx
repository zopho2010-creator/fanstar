import type {ReactNode} from 'react';
import {useNavigate, useParams} from 'react-router-dom';
import {CircleSlash, Ellipsis, FileDiff, History, MessageCircle, Pencil, RotateCcw, Trash2, UserRound} from 'lucide-react';
import {api, fileUrl, randomId, useAuthMedia} from '@/api';
import {viewPictures} from '@/ui/viewer';
import {useLoad} from '@/lib/load';
import {moment} from '@/lib/time';
import type {Collection, Fields, Item, Placement, Run} from '@/protocol';
import {homeOf, closedOf, nameOf, useBotState, whyOf} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {editText} from '@/ui/edit';
import {Face} from '@/ui/Face';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Empty, Ic, Label, Page, Row, Sq, Tick} from '@/ui/parts';
import {ask, attempt, Menu, openPopup, useBusy} from '@/ui/popups';
import {AppIcon} from './AppIcon';
import {useContents, usePendingContents, writeItems} from './contents';
import {FormBox} from './FormBox';
import {valueText} from './values';

const text = (v: unknown) => (typeof v === 'string' ? v : ''), texts = (v: unknown) => (Array.isArray(v) ? (v as string[]) : []);
type Past = {message_id: string; seq: number; bot_id: string; role: 'work' | 'review'; run: Pick<Run, 'id' | 'state' | 'reason' | 'created_at'> & {files: number} | {state: 'queued' | 'stopped'}};

function TaskThumb({id}: {id: string}) {
  const src = useAuthMedia(fileUrl(id));
  return <img src={src ?? undefined} alt="" className="h-20 w-20 rounded-xl object-cover" />;
}

export default function TaskPage() {
  const {id = '', placement = '', item = ''} = useParams(), chat = useStore(s => s.chats[id]), p = useStore(s => (s.chats[id] ? homeOf(s, s.chats[id]).placements[placement] : undefined)), held = useContents(p), pending = usePendingContents(placement), up = `/chat/${id}/c/${placement}`;
  if (!p || p.removed_at) return <Page up={`/chat/${id}`}><Empty>该插件已不存在</Empty></Page>;
  if (!held) return <Page up={up}><Pending of={pending} /></Page>;
  const found = [...held.items.values()].find(i => i.id === item), collection = found && held.manifest.collections[found.collection];
  return found && collection ? <Task chat={chat} placement={p} item={found} collection={collection} up={up} /> : <Page up={up}><Empty>该项已删除</Empty></Page>;
}

function Task({chat, placement, item, collection, up}: {chat: Chat; placement: Placement; item: Item; collection: Collection; up: string}) {
  const s = useStore(), go = useNavigate(), [busy, run] = useBusy(), t = item.body, me = s.me!.id, may = !closedOf(s, chat);
  const state = text(t.state) || 'open', who = text(t.who), reviewer = text(t.reviewer), checks = texts(t.checks), passed = texts(t.passed), images = texts(t.images), bot = chat.bots[who];
  const {data} = useLoad<{items: Past[]}>(`/placements/${placement.id}/items/${item.id}/runs?rev=${placement.items_rev}`), past = data?.items ?? [], work = past.find(p => p.role === 'work'), made = work && 'id' in work.run && work.run.files ? work.run : null;
  const name = (id: string) => (id === me ? '你' : nameOf(s, id, chat)), mine = state === 'review' && (reviewer === me || Boolean(chat.bots[reviewer]));
  const put = (fields: Fields, done?: string) => run(() => attempt(writeItems(placement.id, [{collection: item.collection, id: item.id, fields}]), done).then(() => {}));
  const start = () => put({state: 'doing', reason: null}), again = () => run(() => attempt(api('POST', `/runs/${text(t.run)}/again`)).then(() => {}));
  const form = (title: string, names: string[], more: Fields = {}) => openPopup(
    <FormBox title={title} ok="保存" chat={chat} values={t} done={() => {}} fields={Object.fromEntries(names.map(n => [n, collection.fields[n]]).filter(([, f]) => f))}
      save={values => writeItems(placement.id, [{collection: item.collection, id: item.id, fields: {...values as Fields, ...more}}])} />);
  const back = () => editText({title: '退回原因', value: '', lines: 4, max: 2000, save: reason => writeItems(placement.id, [{collection: item.collection, id: item.id, fields: {state: 'doing', reason}}])});
  const line = state === 'review' ? (mine ? ['待你验收', 'warn'] : [`待${name(reviewer)}验收`, 'warn']) : state === 'doing' && t.trouble ? [text(t.trouble), 'bad'] : state === 'doing' ? [bot && work?.run.state === 'queued' ? '排队中' : '进行中', 'tint'] : state === 'done' ? ['已完成', 'good'] : state === 'dropped' ? ['已取消', 'dim'] : ['未开始', 'dim'];

  const main = !may ? [] : state === 'review' && mine ? [<Btn key="no" size="lg" disabled={busy} onClick={back}>退回</Btn>, <Btn key="yes" size="lg" kind="main" disabled={busy} onClick={() => void put({state: 'done', passed: checks})}>通过</Btn>]
    : state === 'open' && bot ? [<Btn key="go" size="lg" kind="main" disabled={busy} onClick={() => void start()}>由{name(who)}执行</Btn>]
    : state === 'doing' && bot ? (t.trouble && text(t.run) ? [<Btn key="who" size="lg" onClick={() => form('更换执行人', ['who'])}>更换执行人</Btn>, <Btn key="again" size="lg" kind="main" disabled={busy} onClick={() => void again()}>重试</Btn>] : [])
    : state === 'open' || state === 'doing' ? [<Btn key="done" size="lg" kind="main" disabled={busy} onClick={() => void put(reviewer && reviewer !== me ? {state: 'review'} : {state: 'done'})}>{reviewer && reviewer !== me ? '已完成，请验收' : '已完成'}</Btn>] : [];
  const menu = () => [
    {icon: Pencil, label: '编辑', on: () => form('编辑', Object.entries(collection.fields).filter(([, f]) => !f.hidden).map(([k]) => k))},
    {icon: UserRound, label: '更换执行人', on: () => form('更换执行人', ['who'])},
    {icon: History, label: '改动记录', on: () => go(`${up}/history`)},
    state === 'done' || state === 'dropped' ? {icon: RotateCcw, label: '重新打开', on: () => void put({state: 'open', done_at: null, passed: null})} : {icon: CircleSlash, label: '取消任务', on: () => void put({state: 'dropped'})},
    '-' as const,
    {icon: Trash2, label: '删除', danger: true, on: () => void ask({title: '删除这一项？', body: '30 天内可在改动记录中恢复。', yes: '删除'}).then(async yes => { if (yes && await attempt(writeItems(placement.id, [{collection: item.collection, id: item.id, fields: null}]))) go(up, {replace: true}); })},
  ];
  const person = (id: string, field: string, label: string, sub: ReactNode) => <Row s key={field} chev={may} lead={<Face id={id} chat={chat} size={32} still />} t={name(id)} sub={sub} onClick={may ? () => form(label, [field]) : undefined} label={label} />;
  const said = past.find(p => p.role === 'review' && p.bot_id === reviewer);
  return (
    <Page up={up} right={may ? <Menu trigger={<Ic icon={Ellipsis} label="更多" />} items={menu} /> : null}>
      <h1 className="px-2.5 text-[22px] leading-[1.35] font-semibold wrap-anywhere">{text(t.title)}</h1>
      <p className={`px-2.5 pt-1 text-[14px] ${line[1]}`}>{line[0]}{t.due && state !== 'done' ? <span className="dim">，{valueText(collection.fields.due, t.due, s, chat)}前</span> : null}</p>
      {t.trouble && state === 'review' ? <p className="bad px-2.5 pt-1 text-[14px]">{text(t.trouble)}</p> : null}
      {t.reason && state !== 'done' ? <p className="px-2.5 pt-2"><span className="dim">退回原因：</span>{text(t.reason)}</p> : null}
      {t.note ? <p className="px-2.5 pt-3 whitespace-pre-wrap">{text(t.note)}</p> : null}
      {images.length ? <div className="flex flex-wrap gap-2 px-2.5 pt-3">{images.map((id, k) => <button key={id} type="button" aria-label={`图片 ${k + 1}`} onClick={() => void viewPictures(images.map(i => ({src: fileUrl(i), name: ''})), k)}><TaskThumb id={id} /></button>)}</div> : null}
      {checks.length ? <><Label>完成标准</Label><Card inset={42}>{checks.map(c => { const on = passed.includes(c) || state === 'done'; return <Row s wrap key={c} lead={<Tick on={on} />} t={c} onClick={may && mine ? () => void put({passed: on ? passed.filter(x => x !== c) : [...passed, c]}) : undefined} />; })}</Card></> : null}
      {t.result || work || t.message ? (
        <><Label>结果</Label>
          {t.result ? <p className="px-2.5 pb-2.5 whitespace-pre-wrap">{text(t.result)}</p> : null}
          <Card inset={54}>
            {made ? <Row s chev lead={<Sq icon={FileDiff} />} t={`${made.files} 个文件有改动`} onClick={() => go(`/chat/${chat.id}/changes/${work!.bot_id}?run=${made.id}`)} /> : null}
            {past.slice(0, 6).map(p => <Row s chev key={`${p.message_id} ${p.role}`} lead={<Face id={p.bot_id} chat={chat} size={30} still />} t={`${name(p.bot_id)}${p.role === 'review' ? '验收' : '执行'}`} sub={how(p)} right={'created_at' in p.run ? moment(p.run.created_at) : ''} onClick={() => go(`/chat/${chat.id}?at=${p.seq}`)} />)}
            {t.message ? <Row s chev lead={<Sq icon={MessageCircle} />} t="相关讨论" sub={`${name(text(t.by) || item.by_id)}提出`} onClick={() => go(`/chat/${chat.id}?m=${text(t.message)}`)} /> : null}
          </Card></>
      ) : null}
      <Label>成员</Label>
      <Card inset={54}>
        {who ? person(who, 'who', '更换执行人', <Doing chat={chat} id={who} />) : <Row s chev lead={<Sq icon={UserRound} />} t="未指定执行人" onClick={may ? () => form('执行人', ['who']) : undefined} />}
        {reviewer ? person(reviewer, 'reviewer', '更换验收人', said ? `验收，${how(said)}` : '验收') : null}
        <Row s lead={<Face id={text(t.by) || item.by_id} chat={chat} size={32} still />} t={name(text(t.by) || item.by_id)} sub={`${moment(item.created_at)} 提出`} />
      </Card>
      {main.length ? <div className="flex gap-2.5 pt-6 [&>*]:flex-1">{main}</div> : null}
      <p className="words flex items-center gap-1.5 pt-6"><AppIcon of={placement} size={16} />{placement.name}</p>
    </Page>
  );
}
function how({run}: Past) {
  return run.state === 'queued' ? '排队中' : run.state === 'done' ? '已完成' : run.state === 'stopped' ? '已停止' : run.state === 'failed' ? whyOf('reason' in run ? run.reason : undefined) : run.state === 'unknown' ? '状态未知' : '进行中';
}
function Doing({chat, id}: {chat: Chat; id: string}) {
  const bot = chat.bots[id];
  return bot ? <BotDoing chat={chat} id={id} /> : <>执行</>;
}
function BotDoing({chat, id}: {chat: Chat; id: string}) {
  const {text: t, tone} = useBotState(chat.bots[id], chat);
  return <>执行{t ? <>，<span className={tone}>{t}</span></> : null}</>;
}

/** A message becomes an item of the first component with tasks; where there is none yet, one is put there. */
export async function messageToTask(chat: Chat, message: string, words: string, go: (to: string) => void) {
  let place = Object.values(homeOf(useStore.getState(), chat).placements).find(p => p.component_id === 'c_todo' && !p.removed_at)?.id;
  if (!place && !await attempt(api<{id: string}>('POST', `/chats/${chat.id}/components`, {component_id: 'c_todo'}).then(r => { place = r.id; }))) return;
  const {manifest} = await api<{manifest: {collections: Record<string, Collection>}}>('GET', `/placements/${place}/items`), [name, c] = Object.entries(manifest.collections).find(([, c]) => c.tasks)!;
  const lines = words.trim().split('\n'), title = lines[0].slice(0, 80), id = `i_${randomId().replaceAll('-', '')}`, me = useStore.getState().me!.id;
  openPopup(<FormBox title="添加到待办" ok="保存" chat={chat} fields={Object.fromEntries(Object.entries(c.fields).filter(([, f]) => !f.hidden))} values={{title, ...(words.trim().length > title.length ? {note: words.trim().slice(0, 4000)} : {})}}
    done={values => { if (values) go(`/chat/${chat.id}/c/${place}/i/${id}`); }} save={values => writeItems(place!, [{collection: name, id, fields: {...values as Fields, by: me, message}}])} />);
}
