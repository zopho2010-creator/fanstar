import {useState} from 'react';
import {useNavigate} from 'react-router-dom';
import {Check} from 'lucide-react';
import {fileUrl, useAuthMedia} from '@/api';
import type {Field, Item, Placement, TileSize} from '@/protocol';
import {useStore, type Chat} from '@/sync/store';
import {Face} from '@/ui/Face';
import {attempt, notify} from '@/ui/popups';
import {useContents, usePendingContents, writeItems, type Contents} from './contents';
import {inOrder, titleOf, undoChanges} from './values';

// What a plugin shows on the desk: one of three looks, named in its manifest and drawn here, so none of its code runs for it.

export function PluginCard({chat, placement: p, size}: {chat: Chat; placement: Placement; size: TileSize}) {
  const held = useContents(p), {error} = usePendingContents(p.id), card = held?.manifest.card;
  if (!held || !card) return <><Head p={p} />{!held && error ? <span className="dim m-auto text-[14px]">读取失败</span> : null}</>;
  const items = [...held.items.values()].filter(i => i.collection === card.collection);
  if (!items.length) return <><Head p={p} /><span className="dim m-auto text-[14px]">{p.sub}</span></>;
  return card.style === 'image' ? <Picture p={p} items={items} field={card.field ?? ''} /> : card.style === 'number' ? <Sum p={p} held={held} items={items} field={card.field} /> : <List chat={chat} p={p} held={held} items={items} size={size} />;
}
const Head = ({p, right}: {p: Placement; right?: string}) => <span className="tilehead"><b>{p.name}</b>{right ? <span>{right}</span> : null}</span>;

/** The newest picture, over the whole tile. */
function Picture({p, items, field}: {p: Placement; items: Item[]; field: string}) {
  const pictures = items.flatMap(i => { const v = i.body[field], id = Array.isArray(v) ? v[0] : v; return typeof id === 'string' && id ? [{id, at: i.created_at}] : []; }).sort((a, b) => b.at - a.at);
  const src = useAuthMedia(pictures[0] ? fileUrl(pictures[0].id) : null);
  return <>{src ? <img className="tilepic" src={src} alt="" draggable={false} /> : <Head p={p} />}<span className={src ? 'tilecount' : 'dim mt-auto text-[14px]'}>{pictures.length ? `${pictures.length} 张` : p.sub}</span></>;
}
/** One number: a field added up, or how many there are. */
function Sum({p, held, items, field}: {p: Placement; held: Contents; items: Item[]; field?: string}) {
  const of = field ? held.manifest.collections[items[0].collection]?.fields[field] : undefined, sum = field ? items.reduce((n, i) => n + (Number(i.body[field]) || 0), 0) : items.length;
  return <><Head p={p} /><span className="mt-auto min-w-0"><span className="cut block text-[24px] leading-tight font-semibold">{sum.toLocaleString('zh-CN', {maximumFractionDigits: 2})}<small className="pl-1 text-[15px]">{field ? of?.unit : '项'}</small></span><span className="cut dim block text-[13px]">{p.sub}</span></span></>;
}

const isLike = (item: Item, like: Record<string, unknown>) => Object.entries(like).every(([k, v]) => item.body[k] === v);
/** What has a day comes by day, what can be done in its order, anything else the newest first. */
function sorted(items: Item[], fields: Array<[string, Field]>, doable: boolean) {
  const day = fields.find(([, f]) => f.required && (f.type === 'date' || f.type === 'moment'))?.[0], at = (i: Item) => (typeof i.body.order === 'number' ? i.body.order : i.created_at);
  return items.sort((a, b) => (day ? (String(a.body[day]) < String(b.body[day]) ? -1 : String(a.body[day]) > String(b.body[day]) ? 1 : 0) : 0) || (doable ? at(a) - at(b) : b.created_at - a.created_at) || (a.id < b.id ? -1 : 1));
}
function List({chat, p, held, items, size}: {chat: Chat; p: Placement; held: Contents; items: Item[]; size: TileSize}) {
  const go = useNavigate(), me = useStore(s => s.me?.id), [ticked, setTicked] = useState<string[]>([]), card = held.manifest.card!, collection = held.manifest.collections[card.collection], done = card.done ?? [], fields = inOrder(collection?.fields ?? {});
  const who = fields.find(([, f]) => f.type === 'member')?.[0], open = sorted(items.filter(i => !done.some(d => isLike(i, d))), fields, done.length > 0), most = size === 'large' ? 8 : 3;
  const tick = async (item: Item) => {
    // Somebody else has to look at it first: that is decided where all of it can be read.
    if (collection.tasks && item.body.reviewer && item.body.reviewer !== me) { go(`/chat/${chat.id}/c/${p.id}/i/${item.id}`); return; }
    setTicked(t => [...t, item.id]);
    let change = '';
    if (await attempt(writeItems(p.id, [{collection: item.collection, id: item.id, fields: done[0]}]).then(r => { change = r.change; }))) notify('已完成', {tone: 'good', action: {label: '撤销', on: () => void undoChanges([change])}});
    setTicked(t => t.filter(id => id !== item.id));
  };
  return (
    <>
      <Head p={p} right={`${open.length} 项`} />
      {!open.length ? <span className="dim m-auto text-[14px]">全部完成</span> : <span className="tilelist">{open.slice(0, most).map(i => { const title = titleOf(collection, i.body), on = ticked.includes(i.id), person = who && typeof i.body[who] === 'string' ? String(i.body[who]) : ''; return (
        <span key={i.id}>
          {done.length ? <button type="button" className={`ck tap relative z-1${on ? ' y' : ''}`} aria-label={`完成“${title}”`} disabled={on} onClick={() => void tick(i)}>{on ? <Check className="i" /> : null}</button> : null}
          <span className={`cut flex-1${on ? ' dim' : ''}`}>{title}</span>{person && size !== 'small' ? <Face id={person} chat={chat} size={22} still /> : null}
        </span>
      ); })}</span>}
    </>
  );
}
