import {useRef, useState} from 'react';
import {X} from 'lucide-react';
import {fileUrl, useAuthMedia} from '@/api';
import {upload} from '@/chat/attachments';
import {pickFiles} from '@/device';
import type {Field, Fields} from '@/protocol';
import {inside, nameOf} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {pickOne} from '@/ui/edit';
import {Face} from '@/ui/Face';
import {AddPicture, Btn, Card, Ic, Label, Removable, Row, Thumb, Toggle} from '@/ui/parts';
import {ask, attempt, Popup, useBusy, useClose} from '@/ui/popups';
import {viewPictures} from '@/ui/viewer';

/** `save` does the work while the form is still there; without it the values are only given back. */
export interface Form { title: string; fields: Record<string, Field>; values: Fields; ok: string; chat?: Chat; removable?: boolean; done: (values: Fields | null) => void; save?: (values: Fields | 'remove') => Promise<unknown> }
export const PICTURES = 'image/png,image/jpeg,image/webp,image/gif,image/avif';

/** Milliseconds as the field for a date and time wants them, in the time of this device. */
const local = (at: unknown) => (typeof at === 'number' ? new Date(at - new Date(at).getTimezoneOffset() * 60_000).toISOString().slice(0, 16) : '');
const empty = (v: unknown) => v === undefined || v === null || v === '' || (Array.isArray(v) && !v.length);
const tidy = (v: unknown) => (typeof v === 'string' ? v.trim() : Array.isArray(v) ? v.filter(x => typeof x !== 'string' || x.trim()) : v);

/** The one form for contents of components: made from what the fields say about themselves. */
export function FormBox({title, fields, values: old, ok, chat, removable, done, save}: Form) {
  const [values, setValues] = useState<Fields>(() => ({...Object.fromEntries(Object.entries(fields).flatMap(([k, f]) => (f.default === undefined ? [] : [[k, f.default]]))), ...old}));
  const [busy, run] = useBusy(), close = useClose(), told = useRef(false), all = Object.entries(fields).sort((a, b) => (a[1].pos ?? 0) - (b[1].pos ?? 0)), set = (k: string, v: unknown) => setValues(x => ({...x, [k]: v}));
  const missing = all.some(([k, f]) => f.required && f.type !== 'bool' && empty(tidy(values[k])));
  const tell = (result: Fields | null) => { if (!told.current) { told.current = true; done(result); } };
  const go = () => void run(async () => {
    const out = Object.fromEntries(all.flatMap(([k]) => { const v = tidy(values[k]); return empty(v) ? (empty(old[k]) ? [] : [[k, null]]) : [[k, v]]; }));
    if (!save || await attempt(save(out))) { tell(out); close(); }
  });
  const remove = async () => { if (save && await ask({title: '删除这一项？', body: '30 天内可在改动记录中恢复。', yes: '删除'}) && await attempt(save('remove'))) { tell(null); close(); } };
  const kinds = (...types: string[]) => all.filter(([, f]) => types.includes(f.type)), rows = kinds('bool', 'date', 'moment', 'choice', 'member');
  return (
    <Popup title={title} action={<Btn kind="main" disabled={missing || busy} onClick={go}>{ok}</Btn>} onGone={() => tell(null)}>
      <div className="flex flex-col gap-2.5 pb-2">
        {kinds('text', 'long', 'number').map(([k, f], n) => {
          const value = String(values[k] ?? ''), props = {className: 'field', placeholder: f.name || k, 'aria-label': f.name || k, value, autoFocus: n === 0 && !value};
          return (
            <div key={k}>
              {f.type === 'long' ? <textarea {...props} rows={3} maxLength={20_000} onChange={e => set(k, e.target.value)} />
                : f.type === 'number' ? <div className="relative"><input {...props} type="number" step="any" inputMode="decimal" onChange={e => set(k, e.target.value === '' ? null : e.target.valueAsNumber)} />{f.unit ? <span className="dim pointer-events-none absolute top-2.5 right-4">{f.unit}</span> : null}</div>
                : <input {...props} maxLength={2000} onChange={e => set(k, e.target.value)} onKeyDown={e => { if (e.key === 'Enter' && !e.nativeEvent.isComposing && !missing) go(); }} />}
              {f.suggest?.length ? <div className="flex flex-wrap gap-2 pt-2">{f.suggest.slice(0, 12).map(x => <Btn key={x} size="sm" kind={x === value ? 'soft' : 'plain'} onClick={() => set(k, x)}>{x}</Btn>)}</div> : null}
            </div>
          );
        })}
        {rows.length ? <Card>{rows.map(([k, f]) => <Value key={k} name={f.name || k} field={f} value={values[k]} chat={chat} set={v => set(k, v)} />)}</Card> : null}
        {kinds('texts', 'image', 'images').map(([k, f]) => (
          <div key={k}><Label>{f.name || k}</Label>
            {f.type === 'texts' ? <Texts name={f.name || k} value={(values[k] ?? []) as string[]} set={v => set(k, v)} />
              : <Images one={f.type === 'image'} value={(f.type === 'image' ? [values[k]].filter(Boolean) : values[k] ?? []) as string[]} chat={chat} set={v => set(k, f.type === 'image' ? v[0] ?? null : v)} />}</div>
        ))}
        {removable ? <div className="pt-2"><Card><Row s danger t="删除" onClick={() => void remove()} /></Card></div> : null}
      </div>
    </Popup>
  );
}

function Value({name, field, value, chat, set}: {name: string; field: Field; value: unknown; chat?: Chat; set: (value: unknown) => void}) {
  const s = useStore(), clear = empty(value) || field.required ? null : <Ic icon={X} label={`移除${name}`} onClick={() => set(null)} />;
  if (field.type === 'bool') return <Row s t={name} right={<Toggle on={value === true} label={name} onChange={set} />} />;
  if (field.type === 'date' || field.type === 'moment') return (
    <Row s t={name} right={<><input className="text-right" type={field.type === 'date' ? 'date' : 'datetime-local'} aria-label={name} value={field.type === 'date' ? String(value ?? '') : local(value)}
      onChange={e => set(!e.target.value ? null : field.type === 'date' ? e.target.value : new Date(e.target.value).getTime())} />{clear}</>} />
  );
  if (field.type === 'choice') {
    const list = (field.choices ?? []).map(c => ({value: c.id, name: c.name}));
    return <Row s t={name} right={<>{list.find(c => c.value === value)?.name ?? '未选择'}{clear}</>} chev={!clear} onClick={() => pickOne({title: name, value: (value ?? null) as string | null, list, done: set})} />;
  }
  const who = typeof value === 'string' ? value : null;
  return <Row s t={name} right={<>{who ? <><Face id={who} chat={chat} size={24} still />{nameOf(s, who, chat)}</> : '未设置'}{clear}</>} chev={!clear}
    onClick={() => pickOne({title: name, value: who, inset: 54, list: (chat ? inside(chat) : []).map(m => ({value: m.id, name: m.id === s.me?.id ? '我' : nameOf(s, m.id, chat), sub: chat?.members[m.id]?.duty ?? undefined, lead: <Face id={m.id} chat={chat} size={32} still />})), done: set})} />;
}
function Texts({name, value, set}: {name: string; value: string[]; set: (value: string[]) => void}) {
  return (
    <div className="flex flex-col gap-2">{[...value, ''].map((text, k) => (
      <input key={k} className="field" value={text} maxLength={500} placeholder={k === value.length ? '添加一条' : ''} aria-label={`${name} ${k + 1}`} onChange={e => { const next = [...value]; next[k] = e.target.value; set(next); }}
        onBlur={() => { if (k < value.length && !text.trim()) set(value.filter((_, n) => n !== k)); }} />
    ))}</div>
  );
}
function AuthThumb({id}: {id: string}) {
  const src = useAuthMedia(fileUrl(id));
  return <Thumb src={src ?? undefined} name="" onClick={() => src && void viewPictures([{src, name: '图片'}])} />;
}
function Images({one, value, chat, set}: {one: boolean; value: string[]; chat?: Chat; set: (value: string[]) => void}) {
  const [busy, run] = useBusy(), add = () => void run(async () => {
    const files = await pickFiles({accept: PICTURES, many: !one}), done: string[] = [];
    for (const file of files.slice(0, one ? 1 : Math.max(0, 20 - value.length))) await attempt(upload(chat!.id, file).then(f => { done.push(f.id); }));
    if (done.length) set(one ? done : [...value, ...done]);
  });
  return (
    <div className="flex flex-wrap gap-2 px-2.5">
      {value.map(id => <Removable key={id} label="移除图片" onRemove={() => set(value.filter(x => x !== id))}><AuthThumb id={id} /></Removable>)}
      {chat && !(one && value.length) ? <AddPicture disabled={busy} onClick={add} /> : null}
    </div>
  );
}
