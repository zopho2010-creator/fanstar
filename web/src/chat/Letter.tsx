import {useNavigate} from 'react-router-dom';
import {useLoad} from '@/lib/load';
import {moment, time} from '@/lib/time';
import type {LetterPart} from '@/protocol';
import {nameOf} from '@/sync/select';
import {useStore} from '@/sync/store';
import {Face} from '@/ui/Face';
import {Pending} from '@/ui/Pending';
import {Btn, Empty} from '@/ui/parts';
import {openPopup, Popup, useBusy} from '@/ui/popups';
import {cn} from '@/lib/utils';
import {openDirect} from './topics';

// What a friend left with my assistant: in order once the Bot has done that, before that and without it in their own words.

/** `内容：…` and `待答复：…`; whatever else it writes stays as it is. */
export function sectionsOf(text: string): Array<{name: string; text: string}> {
  const pieces = text.split(/^[ \t]*(?:\*\*)?(内容|待答复)(?:\*\*)?[：:](?:\*\*)?[ \t]*/m), out = [];
  if (pieces[0].trim()) out.push({name: '', text: pieces[0].trim()});
  for (let k = 1; k < pieces.length; k += 2) if (pieces[k + 1].trim()) out.push({name: pieces[k], text: pieces[k + 1].trim()});
  return out;
}

export function LetterCard({letter, message, text, live}: {letter: LetterPart; message: string; text: string; live: boolean}) {
  const go = useNavigate(), name = useStore(s => nameOf(s, letter.user_id)), title = `${name === '用户' ? letter.name : name}的留言`, [busy, run] = useBusy();
  const sections = text && !live ? sectionsOf(text) : [{name: live ? '正在整理' : '内容', text: letter.lines.join('\n')}];
  return (
    <section className="job" aria-label={title}>
      <div className="jobhead"><Face id={letter.user_id} size={36} still /><span className="rm"><span className="t">{title}</span><span className="sub">{moment(letter.begin)}{time(new Date(letter.begin)) === time(new Date(letter.end)) ? '' : ` 至 ${time(new Date(letter.end))}`}，{letter.count} 条消息</span></span></div>
      <div className="jobpart">{sections.map((s, k) => <div key={k} className="py-1">{s.name ? <div className="jobname">{s.name}</div> : null}<p className="whitespace-pre-wrap wrap-anywhere">{s.text}</p></div>)}</div>
      <div className="jobpart pairbtn py-3!">
        <Btn kind="soft" onClick={() => openPopup(<Words title={title} message={message} friend={letter.user_id} />)}>查看原文</Btn>
        <Btn kind="main" disabled={busy} onClick={() => void run(() => openDirect(letter.user_id, false, go))}>回复</Btn>
      </div>
    </section>
  );
}
interface Said { messages: Array<{friend: boolean; text: string; at: number}> }
function Words({title, message, friend}: {title: string; message: string; friend: string}) {
  const {data, error, loading, reload} = useLoad<Said>(`/letters/${message}`), name = useStore(s => nameOf(s, friend));
  return (
    <Popup title={title}>
      {data?.messages.length ? <div className="flex flex-col gap-3 pb-3">{data.messages.map((m, k) => <div key={k}><div className="small dim">{m.friend ? name : '留言助手'}，{time(new Date(m.at))}</div><p className={cn('whitespace-pre-wrap wrap-anywhere', !m.friend && 'text-ink2')}>{m.text}</p></div>)}</div>
        : error || loading ? <Pending of={{error, reload}} /> : <Empty>原文已清空</Empty>}
    </Popup>
  );
}
