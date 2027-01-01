import {useState} from 'react';
import {Link, useNavigate, useParams} from 'react-router-dom';
import {ChevronDown, X} from 'lucide-react';
import {api} from '@/api';
import {useLoad} from '@/lib/load';
import {when} from '@/lib/time';
import {Pictures, type Told} from '@/pages/Feedback';
import type {Part} from '@/protocol';
import {partsText} from '@/sync/select';
import {Pending} from '@/ui/Pending';
import {Btn, Ic} from '@/ui/parts';
import {attempt, Menu, useBusy} from '@/ui/popups';
import {Box, Fact, Head, Table} from './parts';
import {RunView} from './RunView';
import {useWorld} from './who';

interface Item extends Told { user_id: string; user: string | null; device: string | null; version: string | null; chat_id: string | null; run_id: string | null }
interface Whole extends Item { message?: {seq: number; parts: Part[]; recalled: boolean} | null }

export function Feedback() {
  const {id} = useParams(), go = useNavigate(), [done, setDone] = useState(false), {data, error, reload} = useLoad<{items: Item[]}>(`/admin/feedback?state=${done ? 'done' : 'open'}`);
  return (
    <>
      <Head title="反馈"><Menu align="start" trigger={<Btn size="sm">{done ? '已处理' : '未处理'}<ChevronDown className="i" /></Btn>} items={() => [{label: '未处理', chosen: !done, on: () => setDone(false)}, {label: '已处理', chosen: done, on: () => setDone(true)}]} /></Head>
      <div className={id ? 'grid items-start gap-4 xl:grid-cols-2' : ''}>
        <div className={id ? 'hidden min-w-0 xl:block' : 'min-w-0'}>{data ? <Table rows={data.items} on={id} open={f => go(`/admin/feedback/${f.id}`)} none="暂无" columns={[
          {name: '内容', grow: true, cell: f => f.text}, {name: '类型', cell: f => (f.kind === 'idea' ? '建议' : '问题')}, {name: '用户', cell: f => f.user ?? '用户'}, {name: '时间', cell: f => when(f.created_at)},
        ]} /> : <Pending of={{error, reload}} />}</div>
        {id ? <One key={id} id={id} changed={() => void reload()} /> : null}
      </div>
    </>
  );
}
function One({id, changed}: {id: string; changed: () => void}) {
  const {data: f, error, reload} = useLoad<Whole>(`/admin/feedback/${id}`), [reply, setReply] = useState(''), [busy, run] = useBusy(), go = useNavigate(), world = useWorld(undefined);
  const send = (what: {reply?: string; done?: boolean}, told: string) => void run(async () => { if (await attempt(api('PATCH', `/admin/feedback/${id}`, what), told)) { setReply(''); await reload(); changed(); } });
  if (!f) return <Pending of={{error, reload}} />;
  return (
    <Box>
      <div className="flex items-start gap-2 pb-2"><p className="flex-1 pt-1.5 text-[15px] font-semibold whitespace-pre-wrap wrap-anywhere">{f.text}</p><Ic icon={X} label="关闭" onClick={() => go('/admin/feedback')} /></div>
      <Fact name="用户"><Link className="tap underline" to={`/admin/users/${f.user_id}`}>{f.user ?? '用户'}</Link></Fact>
      <Fact name="设备">{f.device ?? '未知'}</Fact><Fact name="版本">{f.version ?? '未知'}</Fact>
      <div className="flex flex-col gap-3 pt-3">
        <Pictures of={f.id} n={f.pictures} />
        {f.message ? <><b className="text-[14px] font-semibold">附带的消息和运行过程</b><div className="bub self-start">{f.message.recalled ? '消息已撤回' : partsText(world, f.message.parts) || '（无文字）'}</div></> : null}
        {f.run_id ? <RunView id={f.run_id} brief /> : null}
        {f.chat_id && f.message ? <Link className="tap self-start text-[14px] underline" to={`/admin/chats?user=${f.user_id}&chat=${f.chat_id}&at=${f.message.seq}${f.run_id ? `&run=${f.run_id}` : ''}`}>查看聊天</Link> : null}
        {f.reply ? <div className="box"><div className="dim text-[13px]">已回复</div><p className="whitespace-pre-wrap wrap-anywhere">{f.reply}</p></div> : null}
        <textarea className="field" rows={3} maxLength={2000} value={reply} placeholder="回复用户" aria-label="回复用户" onChange={e => setReply(e.target.value)} />
        <div className="flex justify-end gap-2">
          <Btn disabled={busy || !reply.trim()} onClick={() => send({reply}, '已发送')}>发送回复</Btn>
          {f.state === 'done' ? <Btn disabled={busy} onClick={() => send({done: false}, '已恢复')}>恢复为未处理</Btn> : <Btn kind="main" disabled={busy} onClick={() => send({done: true, ...(reply.trim() ? {reply} : {})}, '已处理')}>标记为已处理</Btn>}
        </div>
      </div>
    </Box>
  );
}
