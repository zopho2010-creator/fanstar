import {useEffect, useRef, useState} from 'react';
import {useNavigate, useSearchParams} from 'react-router-dom';
import {Plus} from 'lucide-react';
import {api, apiUrl, randomId, useAuthMedia} from '@/api';
import {pickFiles} from '@/device';
import {pageVersion, unsaved} from '@/lib/fresh';
import {useLoad} from '@/lib/load';
import {moment} from '@/lib/time';
import {guessImageMime} from '@/panel/market';
import {Pending} from '@/ui/Pending';
import {AddPicture, Btn, Card, Empty, Ic, Page, Removable, Row, Seg, Thumb, Toggle} from '@/ui/parts';
import {attempt, notify, openPopup, Popup, useBusy} from '@/ui/popups';
import {viewPictures} from '@/ui/viewer';

export interface Told { id: string; kind: 'problem' | 'idea'; text: string; state: 'open' | 'done'; reply: string | null; replied_at: number | null; pictures: number; created_at: number }
const MOST = 6, LARGEST = 10 * 2 ** 20;

export function Feedback() {
  const {data, error, reload} = useLoad<{items: Told[]}>('/feedback'), go = useNavigate();
  return (
    <Page title="意见反馈" up="/me" right={<Ic icon={Plus} label="新建反馈" onClick={() => go('/me/feedback/new')} />}>
      {data?.items.length ? <Card>{data.items.map(f => <Row s key={f.id} t={f.text} sub={f.reply ? `回复：${f.reply}` : moment(f.created_at)} right={f.state === 'done' ? '已处理' : '处理中'} onClick={() => openPopup(<One told={f} />)} />)}</Card> : null}
      {data && !data.items.length ? <Empty>暂无反馈</Empty> : <Pending of={{data, error, reload}} />}
    </Page>
  );
}
function One({told}: {told: Told}) {
  return (
    <Popup title="意见反馈">
      <div className="flex flex-col gap-3 pb-3">
        <div className="dim text-[13px]">{moment(told.created_at)}，{told.state === 'done' ? '已处理' : '处理中'}</div>
        <p className="whitespace-pre-wrap wrap-anywhere">{told.text}</p>
        <Pictures of={told.id} n={told.pictures} />
        {told.reply ? <div className="box"><div className="dim text-[13px]">管理员回复{told.replied_at ? `，${moment(told.replied_at)}` : ''}</div><p className="whitespace-pre-wrap wrap-anywhere">{told.reply}</p></div> : null}
      </div>
    </Popup>
  );
}
export const Pictures = ({of, n}: {of: string; n: number}) => (n ? <div className="flex flex-wrap gap-2">{Array.from({length: n}, (_, k) => <Shown key={k} url={apiUrl(`/feedback/${of}/pictures/${k}`)} />)}</div> : null);
function Shown({url}: {url: string}) {
  const src = useAuthMedia(url);
  return <button type="button" aria-label="查看图片" onClick={() => src && viewPictures([{src, name: '图片'}])}><img src={src ?? undefined} alt="图片" className="h-[104px] min-w-[60px] rounded-xl bg-fill object-cover" /></button>;
}

/** With `?message=` it is about that one. */
export function WriteFeedback() {
  const go = useNavigate(), about = useSearchParams()[0].get('message'), [idea, setIdea] = useState(false), [text, setText] = useState(''), [along, setAlong] = useState(true), [pictures, setPictures] = useState<Array<{file: File; src: string}>>([]), [busy, run] = useBusy();
  // Sent again after a bad connection, it is still one, and goes on with the pictures that are missing.
  const [client_id] = useState(() => randomId()), sent = useRef(new Set<File>()), made = useRef(pictures), held = useRef(false);
  useEffect(() => { made.current = pictures; held.current = Boolean(text.trim() || pictures.length); }, [text, pictures]);
  useEffect(() => { const holds = () => held.current; unsaved.add(holds); return () => { unsaved.delete(holds); made.current.forEach(p => URL.revokeObjectURL(p.src)); }; }, []);
  const add = async () => {
    const files = await pickFiles({accept: 'image/png,image/jpeg,image/webp,image/gif'}), fit = files.filter(f => f.size <= LARGEST).slice(0, MOST - pictures.length);
    if (fit.length < files.length) notify(`最多 ${MOST} 张图片，每张不超过 10 MB`);
    setPictures(old => [...old, ...fit.map(file => ({file, src: URL.createObjectURL(file)}))]);
  };
  const send = () => void run(async () => {
    const work = async () => {
      const {id} = await api<{id: string}>('POST', '/feedback', {client_id, kind: idea ? 'idea' : 'problem', text: text.trim(), message_id: about && along ? about : undefined, version: pageVersion()});
      for (const {file} of pictures) if (!sent.current.has(file)) { await api('PUT', `/feedback/${id}/pictures`, new Blob([file], {type: guessImageMime(file)})); sent.current.add(file); }
    };
    if (await attempt(work(), '已提交')) { if (about) go(-1); else go('/me/feedback', {replace: true}); }
  });
  return (
    <Page title="意见反馈" up="/me/feedback" right={<Btn kind="main" disabled={busy || !text.trim()} onClick={send}>提交</Btn>}>
      <div className="flex flex-col gap-3">
        <Seg value={idea ? 'idea' : 'problem'} list={[['problem', '问题'], ['idea', '建议']]} onChange={kind => setIdea(kind === 'idea')} />
        <textarea className="field" rows={6} maxLength={4000} value={text} placeholder={idea ? '你的建议' : '遇到的问题'} aria-label="反馈内容" onChange={e => setText(e.target.value)} />
        <div className="flex flex-wrap gap-2.5">
          {pictures.map((p, k) => <Removable key={p.src} label="移除图片" disabled={busy} onRemove={() => { URL.revokeObjectURL(p.src); setPictures(old => old.filter(x => x !== p)); }}><Thumb src={p.src} name={p.file.name} onClick={() => void viewPictures(pictures.map(x => ({src: x.src, name: x.file.name})), k)} /></Removable>)}
          {pictures.length < MOST ? <AddPicture disabled={busy} onClick={() => void add()} /> : null}
        </div>
        {about ? <Card><Row s t="附带这条消息和运行过程" right={<Toggle on={along} label="附带这条消息和运行过程" onChange={setAlong} />} /></Card> : null}
        <p className="words">提交给管理员。</p>
      </div>
    </Page>
  );
}
