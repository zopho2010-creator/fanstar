import {useNavigate} from 'react-router-dom';
import {Ellipsis, Pencil, ScrollText, Trash2, X} from 'lucide-react';
import {api} from '@/api';
import {since} from '@/lib/time';
import type {Memory} from '@/protocol';
import {chatName, nameOf, type S} from '@/sync/select';
import {useStore} from '@/sync/store';
import {editText} from '@/ui/edit';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Empty, Gap, Ic, Row, Toggle} from '@/ui/parts';
import {ask, attempt, Menu, notify, openPopup, Popup, useClose} from '@/ui/popups';
import {placeName, useFresh, useMemories, type Query} from './load';

const called = (s: S, m: Memory) => (m.by_id === s.me?.id ? '你' : nameOf(s, m.by_id));
export const forget = async (m: Memory) => await ask({title: '删除这条记忆？', body: '不能恢复。', yes: '删除'}) && await attempt(api('DELETE', `/memories/${m.id}`));

/** Memories, each with a way to take it away. `where`: say whose they are. */
export function Memories({of, where, none}: {of: Query; where?: boolean; none: string}) {
  const s = useStore(), {items, more, error, ready, next, reload} = useMemories(of);
  if (!items.length) return ready && !error ? <Empty>{none}</Empty> : <Pending of={{error, reload}} />;
  return (
    <>
      <Pending of={{data: items, error}} />
      <Card>{items.map(m => <Row s key={m.id} t={m.text.replace(/^#+ /, '')} label={m.text.slice(0, 60)} sub={[where ? placeName(s, m) : '', since(m.created_at), m.always ? '始终生效' : ''].filter(Boolean).join('，')} onClick={() => openMemory(m.id)} right={<Ic icon={X} label="删除" onClick={() => void forget(m)} />} />)}</Card>
      {more ? <div className="pt-3 text-center"><Btn onClick={next}>更多</Btn></div> : null}
    </>
  );
}

export const openMemory = (id: string) => { openPopup(<One id={id} />); };
function One({id}: {id: string}) {
  const path = `/memories/${id}`, s = useStore(), go = useNavigate(), close = useClose(), {data: m, error, reload} = useFresh<Memory>(path);
  if (!m || m.deleted) return <Popup title="记忆"><div className="min-h-24">{m || error?.status === 404 ? <Empty>该记忆已删除</Empty> : <Pending of={{error, reload}} />}</div></Popup>;
  const {source} = m, from = source.chat_id ? s.chats[source.chat_id] : undefined, group = m.scope === 'member' ? s.chats[m.place_id.split('/')[0]] : undefined;
  // A Bot wrote it down while it worked: the answer that work ended in.
  const answer = source.run_id ? from?.runs[source.run_id]?.replies?.at(-1)?.message_id : undefined, seq = source.seq ?? from?.messages.find(x => x.id === answer)?.seq;
  const to = from && seq ? `/chat/${from.id}?at=${seq}` : undefined;
  const remove = async () => { if (await forget(m)) close(); };
  const share = async () => { if (await ask({title: '添加到群简介？', body: '群成员和 Bot 可见。', yes: '添加', danger: false}) && await attempt(api('POST', `${path}/confirm`), '已添加')) close(); };
  const edit = () => editText({title: '编辑记忆', value: m.text, max: 8000, lines: 8, save: async text => { if ((await api<{masked: boolean}>('PATCH', path, {text})).masked) notify('已修改，密钥已隐藏'); }});
  const menu = () => [
    {icon: Pencil, label: '编辑', on: edit},
    group && group.owner_id === s.me?.id ? {icon: ScrollText, label: '添加到群简介', on: () => void share()} : null,
    '-' as const,
    {icon: Trash2, label: '删除', danger: true, on: () => void remove()},
  ];
  return (
    <Popup title="记忆" cancel="关闭" action={<Menu trigger={<Ic icon={Ellipsis} label="更多" />} items={menu} />}>
      <div className="pb-2">
        <p className="px-2.5 pt-1 pb-4 whitespace-pre-wrap select-text wrap-anywhere">{m.text}</p>
        <Card>
          <Row s t="记录人" right={`${called(s, m)}，${since(m.created_at)}`} />
          <Row s t="保存位置" right={placeName(s, m)} />
          {from && to ? <Row s chev t="查看原消息" right={chatName(s, from)} onClick={() => { close(); go(to); }} /> : null}
        </Card>
        <Gap />
        <Card><Row s t="始终生效" right={<Toggle on={m.always} label="始终生效" onChange={always => attempt(api('PATCH', path, {always}))} />} /></Card>
      </div>
    </Popup>
  );
}
