import {useMemo, useState, type ReactNode} from 'react';
import {ChevronDown, FileCode} from 'lucide-react';
import {api} from '@/api';
import type {Answer, Ask, Schema} from '@/protocol';
import {askTitle, countText, fileName, folderOf, nameOf} from '@/sync/select';
import {useStore} from '@/sync/store';
import {Btn, Row, Sq, Tick} from '@/ui/parts';
import {attempt, Menu, openPopup, Popup, useBusy} from '@/ui/popups';
import {DiffView} from './DiffView';

/** Said in one short line, and answered with yes or no. */
export const plainAsk = (ask: Ask) => { const text = ask.detail || ask.title; return ask.about !== 'question' && !ask.diffs.length && (Boolean(ask.detail) || !ask.paths.length) && text.length <= 80 && !text.includes('\n'); };

/** What a Bot wants to know before it goes on: what it is about to do, in full, and two equal buttons. */
export function AskCard({run, pos, ask, decider, n, head}: {run: string; pos: number; ask: Ask; decider: string; n?: string; head?: ReactNode}) {
  const me = useStore(s => s.me?.id), name = useStore(s => nameOf(s, decider)), [busy, start] = useBusy(), may = me === decider;
  const answer = (value: Answer) => start(() => attempt(api('POST', `/runs/${run}/answers/${pos}`, value)));
  const title = askTitle(ask), question = ask.about === 'question', note = question ? ask.detail : ask.title !== title ? ask.title : '';
  return (
    <section className="ask" aria-label={title}>
      {head}
      {head && !question ? null : <div className="flex items-baseline justify-between px-1"><b>{title}</b><span className="dim small">{n}</span></div>}
      {note && note !== ask.detail ? <p>{note}</p> : question && ask.detail ? <p>{ask.detail}</p> : null}
      {question ? <Question ask={ask} may={may} busy={busy} answer={answer} /> : (
        <>
          <div className="askd">
            {ask.detail && ask.detail !== title && !ask.diffs.length ? <><div className="code">{ask.detail}</div>{ask.cut ? <p className="warn small pt-2">内容过长，这里只有前 {countText(ask.detail.length)}字</p> : null}</> : null}
            {ask.diffs.map(d => <Row s key={d.path} lead={<Sq icon={FileCode} />} t={fileName(d.path)} sub={folderOf(d.path)} right={<span className="tint">查看改动</span>} onClick={() => openPopup(<Popup title={fileName(d.path)} width={760}><DiffView diff={d} /></Popup>)} />)}
            {!ask.diffs.length && ask.paths.length && (!ask.detail || ask.detail === title) ? ask.paths.map(p => <div key={p} className="code">{p}</div>) : null}
          </div>
          {may ? <Permission ask={ask} busy={busy} answer={answer} /> : null}
        </>
      )}
      {may ? null : <p className="warn mt-3">等待{name}确认</p>}
    </section>
  );
}

export function Permission({ask, busy, answer, small}: {small?: boolean; ask: Ask; busy: boolean; answer: (value: Answer) => void}) {
  const yes = ask.options.filter(o => o.kind.startsWith('allow')), no = ask.options.filter(o => !o.kind.startsWith('allow'));
  const once = yes.find(o => o.kind === 'allow_once') ?? yes[0], never = no.find(o => o.kind === 'reject_once') ?? no[0], more = yes.filter(o => o !== once);
  const size = small ? 'sm' : '';
  const words: Record<string, string> = {allow_always: '允许，本次聊天不再询问'};
  return (
    <div className={small ? 'flex gap-2' : 'pairbtn'}>
      <Btn size={size} disabled={busy} onClick={() => answer(never ? {option: never.id} : 'decline')}>拒绝</Btn>
      {more.length ? (
        <span className="split">
          <Btn size={size} kind="main" disabled={busy} onClick={() => answer({option: once.id})}>允许</Btn>
          <Menu trigger={<Btn size={size} kind="main" disabled={busy} aria-label="其他允许方式"><ChevronDown className="i" /></Btn>} items={() => more.map(o => ({label: words[o.kind] && more.length === 1 ? words[o.kind] : o.name, on: () => answer({option: o.id})}))} />
        </span>
      ) : <Btn size={size} kind="main" disabled={busy || !once} onClick={() => answer({option: once.id})}>允许</Btn>}
    </div>
  );
}

interface Field { name: string; title: string; many: boolean; free: 'text' | 'number' | null; choices: Array<[string | boolean, string]>; required: boolean }
function fieldsOf(schema: Schema | null): Field[] {
  return Object.entries(schema?.properties ?? {}).map(([name, field]) => {
    const from = field.type === 'array' ? field.items ?? {} : field, named = from.oneOf ?? from.anyOf;
    const choices: Field['choices'] = named ? named.map(o => [o.const, o.title ?? o.const]) : from.enum ? from.enum.map((v, k) => [v, from.enumNames?.[k] ?? v]) : from.type === 'boolean' ? [[true, '是'], [false, '否']] : [];
    return {name, title: field.title ?? field.description ?? '', many: field.type === 'array', choices, required: Boolean(schema?.required?.includes(name)), free: choices.length ? null : from.type === 'number' || from.type === 'integer' ? 'number' : 'text'};
  });
}
function Question({ask, may, busy, answer}: {ask: Ask; may: boolean; busy: boolean; answer: (value: Answer) => void}) {
  const fields = useMemo(() => fieldsOf(ask.fields), [ask.fields]), [values, setValues] = useState<Record<string, unknown>>({}), [option, setOption] = useState('');
  const pick = (f: Field, value: string | boolean) => setValues(old => {
    if (!f.many) return {...old, [f.name]: old[f.name] === value ? undefined : value};
    const now = (old[f.name] as unknown[] | undefined) ?? [];
    return {...old, [f.name]: now.includes(value) ? now.filter(v => v !== value) : [...now, value]};
  });
  const given = Object.fromEntries(Object.entries(values).flatMap(([k, v]) => {
    if (v === undefined || v === '' || (Array.isArray(v) && !v.length)) return [];
    const f = fields.find(x => x.name === k);
    if (f?.free === 'number' && typeof v === 'string') {
      const t = v.trim();
      if (!t || Number.isNaN(Number(t))) return [];
      return [[k, Number(t)]];
    }
    return [[k, v]];
  }));
  const ready = fields.length ? Object.keys(given).length > 0 && fields.every(f => !f.required || f.name in given) : Boolean(option);
  return (
    <>
      <div className="askd">
        {fields.map(f => (
          <div key={f.name}>
            {f.title && f.title !== ask.title ? <div className="small dim pt-1 pb-0.5">{f.title}</div> : null}
            {f.choices.map(([value, name]) => { const on = f.many ? ((values[f.name] as unknown[] | undefined) ?? []).includes(value) : values[f.name] === value;
              return <Row s wrap key={String(value)} lead={<Tick on={on} />} t={name} onClick={may ? () => pick(f, value) : undefined} />; })}
            {f.free && may ? <textarea className="field my-1" rows={1} inputMode={f.free === 'number' ? 'decimal' : undefined} value={String(values[f.name] ?? '')} aria-label={f.title || ask.title}
              onChange={e => setValues({...values, [f.name]: e.target.value})} /> : null}
          </div>
        ))}
        {fields.length ? null : ask.options.map(o => <Row s wrap key={o.id} lead={<Tick on={option === o.id} />} t={o.name} onClick={may ? () => setOption(o.id) : undefined} />)}
      </div>
      {may ? <div className="pairbtn"><Btn disabled={busy} onClick={() => answer('decline')}>跳过</Btn><Btn kind="main" disabled={busy || !ready} onClick={() => answer(fields.length ? {values: given} : {option})}>提交</Btn></div> : null}
    </>
  );
}

/** What was decided, in one line. */
export function answered(ask: Ask): string {
  const title = askTitle(ask);
  if (!ask.answer) return `未回答：${title}`;
  if (ask.answer === 'decline') return ask.about === 'question' ? `已跳过：${title}` : `已拒绝：${title}`;
  if ('option' in ask.answer) { const id = ask.answer.option, option = ask.options.find(o => o.id === id); return ask.about === 'question' ? `${title}：${option?.name ?? id}` : `${option?.kind.startsWith('allow') ? '已允许' : '已拒绝'}：${title}`; }
  const given = ask.answer.values, fields = fieldsOf(ask.fields);
  return `${title}${/[?？]$/.test(title) ? ' ' : '：'}${fields.filter(f => f.name in given).map(f => [given[f.name]].flat().map(v => f.choices.find(c => c[0] === v)?.[1] ?? String(v)).join('、')).join('，')}`;
}
