import {useState} from 'react';
import {useNavigate, useParams} from 'react-router-dom';
import {api, randomId} from '@/api';
import {useLoad} from '@/lib/load';
import {useHasSide, useIsDesktop} from '@/lib/media';
import type {Collection, Draft, Edit, Fields, Item, Manifest} from '@/protocol';
import {inside, nameOf, useHome} from '@/sync/select';
import {setDraft, useStore, type Chat} from '@/sync/store';
import {Pending} from '@/ui/Pending';
import {BackButton, Btn, Empty, Page} from '@/ui/parts';
import {attempt, useBusy} from '@/ui/popups';
import {AppIcon, Lucide} from './AppIcon';
import {itemKey} from './contents';
import {useVersion} from './convert';
import {FRIEND, Frame, type BarButton} from './Frame';
import type {Component} from './library';
import {taken} from './Made';
import {placePath} from './Panel';

/** Who appears in made-up contents: the people of the chat, or oneself and somebody made up. */
const cast = (chat: Chat, me: string) => {
  const people = inside(chat).map(m => m.id).filter(id => !chat.bots[id]);
  return people.length > 1 ? people : [me, FRIEND];
};
/** A Bot cannot know the ids of people, so a sample leaves them out; they take turns here. */
const peopled = (body: Fields, of: Collection | undefined, ids: string[], n: number): Fields =>
  ({...Object.fromEntries(Object.entries(of?.fields ?? {}).filter(([, f]) => f.type === 'member').map(([k], at) => [k, ids[(n + at) % ids.length]])), ...body});

/** A component before it is anywhere: it runs as it will, with made-up contents nobody else sees. */
export default function DraftPage() {
  const {id = '', draft = ''} = useParams(), chat = useStore(s => s.chats[id]), d = chat?.drafts[draft], {data, error, reload} = useLoad<{manifest: Manifest}>(d ? `/code/${d.hash}` : null);
  if (!d) return <Page up={`/chat/${id}`}><Empty>该预览已不存在</Empty></Page>;
  return data ? <Look key={d.hash} chat={chat} draft={d} manifest={data.manifest} /> : <Page title={d.name} up={`/chat/${id}`}><Pending of={{error, reload}} /></Page>;
}
function Look({chat, draft: d, manifest}: {chat: Chat; draft: Draft; manifest: Manifest}) {
  const s = useStore(), go = useNavigate(), desktop = useIsDesktop(), beside = useHasSide(), [bar, setBar] = useState<BarButton[]>([]), [busy, run] = useBusy(), home = useHome(chat), here = taken(home, d), up = `/chat/${chat.id}`;
  const by = chat.runs[d.run_id]?.bot_id, me = s.me!.id, mine = !d.user_id || d.user_id === me;
  const [items, setItems] = useState(() => new Map(Object.entries(manifest.sample).flatMap(([collection, list]) => list.map((body, n): [string, Item] => {
    const at = Date.now() - (list.length - n) * 3_600_000, i: Item = {collection, id: `i_sample${n}`, body: peopled(body, manifest.collections[collection], cast(chat, me), n), by_kind: 'user', by_id: me, created_at: at, updated_at: at, deleted: false};
    return [itemKey(i), i];
  }))));
  const write = async (edits: Edit[]) => {
    setItems(old => {
      const all = new Map(old), now = Date.now();
      for (const e of edits) {
        const id = e.id ?? `i_${randomId().replaceAll('-', '')}`, key = itemKey({collection: e.collection, id}), was = all.get(key);
        if (!e.fields) all.delete(key);
        else all.set(key, {...(was ?? {collection: e.collection, id, by_kind: 'user', by_id: me, created_at: now, deleted: false}), updated_at: now, body: Object.fromEntries(Object.entries({...was?.body, ...e.fields}).filter(([, v]) => v !== null))});
      }
      return all;
    });
  };
  const take = () => run(async () => {
    const done = await attempt((async () => {
      const {id, placement_id} = await api<{id: string; placement_id: string}>('POST', `/drafts/${d.id}/take`, {chat_id: chat.id}), old = home.placements[placement_id];
      if (!old || old.hash === d.hash) return;
      const next = (await api<Component>('GET', `/components/${id}`)).versions.find(v => v.hash === d.hash);
      if (next) await useVersion(placement_id, next);
    })(), '已添加到聊天和“我的插件”');
    if (done) go(up, {replace: true});
  });
  const fix = (error: string) => { setDraft(chat.id, {text: `${chat.kind === 'group' && by ? `@${nameOf(s, by, chat)} ` : ''}插件“${d.name}”预览时出错了，帮我修好：\n${error.slice(0, 1500)}`}); go(up); };
  return (
    <>
      <header className="hd pl-1.5!"><BackButton up={up} /><AppIcon of={d} size={30} /><span className="rm"><span className="t">{d.name}</span><span className="sub">{mine || here ? '预览（示例数据）' : `预览（示例数据 · 待${nameOf(s, d.user_id, chat)}添加）`}</span></span>
        <span className="flex items-center gap-1">{bar.map((b, k) => <Btn key={k} kind="bare" className="ic" aria-label={b.label} title={b.label} onClick={b.press}><Lucide name={b.icon} /></Btn>)}
          {here ? <Btn onClick={() => go(placePath(chat, here, beside))}>打开</Btn> : mine ? <Btn kind="main" disabled={busy} onClick={() => void take()}>添加到聊天</Btn> : null}</span></header>
      <Frame preview chat={chat} hash={d.hash} manifest={manifest} items={items} wide={desktop} onBar={setBar} write={write} fix={fix} />
    </>
  );
}
