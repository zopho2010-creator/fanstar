import {useEffect, useState} from 'react';
import {useNavigate, useParams} from 'react-router-dom';
import {Undo2} from 'lucide-react';
import {api} from '@/api';
import {useLoad} from '@/lib/load';
import {moment} from '@/lib/time';
import type {Change, Fields, Manifest} from '@/protocol';
import {homeOf, nameOf} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {Face} from '@/ui/Face';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Empty, Label, Page, Row} from '@/ui/parts';
import {attempt, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {useContents, writeItems} from './contents';
import {keepSeat} from './layout';
import {OpenPlacement} from './Panel';
import {changeText, inOrder, titleOf, undoChanges, valueText} from './values';

/** One component as a whole page. */
export default function PlacementPage() {
  const {id = '', placement = ''} = useParams(), chat = useStore(s => s.chats[id]), p = useStore(s => (s.chats[id] ? homeOf(s, s.chats[id]).placements[placement] : undefined)), there = Boolean(p && !p.removed_at);
  useEffect(() => { if (there) keepSeat(id, {open: placement}); }, [id, placement, there]);
  return p ? <OpenPlacement key={p.id} chat={chat} placement={p} /> : <Page up={`/chat/${id}`}><Empty>该插件已不存在</Empty></Page>;
}

interface Past extends Change { items: Array<{collection: string; id: string; before: Fields | null; now: Fields | null}> }
export function PlacementHistory() {
  const {id = '', placement = ''} = useParams(), s = useStore(), go = useNavigate(), chat = s.chats[id], p = chat && homeOf(s, chat).placements[placement], held = useContents(p), up = `/chat/${id}/c/${placement}`;
  const [older, setOlder] = useState<Past[]>([]), [end, setEnd] = useState(false), [busy, run] = useBusy();
  // Read again when something was done.
  const {data, error, reload} = useLoad<{items: Past[]}>(p ? `/placements/${placement}/history?rev=${p.items_rev}` : null), first = data?.items ?? [], list = [...first, ...older.filter(o => !first.some(f => f.id === o.id))];
  if (!p) return <Page title="改动记录" up={up}><Empty>该插件已不存在</Empty></Page>;
  const more = () => run(() => attempt(api<{items: Past[]}>('GET', `/placements/${placement}/history?before=${list.at(-1)?.created_at}`).then(({items}) => { setOlder([...older, ...items]); setEnd(items.length < 50); })));
  return (
    <Page title="改动记录" up={up}>
      {!list.length && !data ? <Pending of={{error, reload}} /> : data && !list.length ? <Empty>暂无改动记录</Empty> : (
        <Card inset={54}>{list.map(c => (
          <Row s key={c.id} lead={<Face id={c.by_id} chat={chat} size={32} still />} t={`${c.by_id === s.me?.id ? '你' : nameOf(s, c.by_id, chat)}${changeText(c)}`}
            sub={c.items.slice(0, 3).map(i => titleOf(held?.manifest.collections[i.collection], i.before ?? i.now)).join('、')} right={c.undone ? '已撤销' : moment(c.created_at)} onClick={() => held && openPopup(<One change={c} chat={chat} manifest={held.manifest} go={go} />)} />
        ))}</Card>
      )}
      {list.length >= 50 && !end ? <div className="pt-3 text-center"><Btn disabled={busy} onClick={() => void more()}>更早</Btn></div> : null}
      <p className="words mt-3">改动记录保留 30 天，期间可恢复。</p>
    </Page>
  );
}
function One({change: c, chat, manifest}: {change: Past; chat: Chat; manifest: Manifest; go: unknown}) {
  const s = useStore(), close = useClose(), [busy, run] = useBusy(), rest = c.added + c.changed + c.removed - c.items.length;
  const back = (i: Past['items'][number]) => run(async () => {
    const now = i.now ?? {}, fields = {...Object.fromEntries(Object.keys(now).filter(k => !(k in i.before!)).map(k => [k, null])), ...i.before};
    if (await attempt(writeItems(c.placement_id, [{collection: i.collection, id: i.id, fields}]), '已恢复')) close();
  });
  return (
    <Popup title={changeText(c)} cancel="关闭" action={c.undone ? <span className="dim small">已撤销</span> : <Btn kind="soft" icon={Undo2} disabled={busy} onClick={() => void run(async () => { await undoChanges([c.id]); close(); })}>撤销</Btn>}>
      <div className="pb-2">
        {c.items.map(i => {
          const collection = manifest.collections[i.collection], fields = inOrder(collection?.fields ?? {});
          const lines = i.before ? fields.filter(([k]) => valueText(collection.fields[k], i.before![k], s, chat)) : [];
          return (
            <div key={`${i.collection} ${i.id}`}><Label>{titleOf(collection, i.before ?? i.now)}</Label>
              <Card>{i.before ? <>{lines.map(([k, f]) => <Row s wrap key={k} t={<span className="dim font-normal">{f.name || k}</span>} right={<span className="text-right text-ink">{valueText(f, i.before![k], s, chat)}</span>} />)}<Row s t={<span className="tint">恢复到此版本</span>} label="恢复到此版本" onClick={() => void back(i)} /></> : <Row s t={i.now ? '新增' : '新增后已删除'} />}</Card></div>
          );
        })}
        {rest > 0 ? <p className="words pt-3">另有 {rest} 项</p> : null}
      </div>
    </Popup>
  );
}
