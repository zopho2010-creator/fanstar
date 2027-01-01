import {useState} from 'react';
import {Btn, Card, Chosen, Row} from './parts';
import {attempt, openPopup, Popup, useBusy, useClose} from './popups';

/** Changing one line of text in a popup. `save` says whether it worked; then it closes. */
export const editText = (props: Line) => { openPopup(<TextBox {...props} />); };
export const editName = (value: string, save: (name: string) => Promise<unknown>, {title = '名称', max = 40} = {}) => editText({title, value, max, save});
interface Line { title: string; value: string; hint?: string; max?: number; empty?: boolean; lines?: number; type?: string; note?: string; save: (value: string) => Promise<unknown> }
function TextBox({title, value: old, hint, max = 40, empty, lines = 1, type = 'text', note, save}: Line) {
  const [value, setValue] = useState(old), close = useClose(), [busy, run] = useBusy(), ready = (empty || value.trim()) && value.trim() !== old;
  const go = () => { if (ready) void run(async () => { if (await attempt(save(value.trim()))) close(); }); };
  const props = {className: 'field', value, maxLength: max, placeholder: hint, 'aria-label': title, autoFocus: true};
  return (
    <Popup title={title} action={<Btn kind="main" disabled={!ready || busy} onClick={go}>保存</Btn>}>
      <div className="pb-2">{lines > 1 ? <textarea {...props} rows={lines} onChange={e => setValue(e.target.value)} />
        : <input {...props} type={type} onChange={e => setValue(e.target.value)} onKeyDown={e => { if (e.key === 'Enter' && !e.nativeEvent.isComposing) go(); }} />}{note ? <p className="words pt-2">{note}</p> : null}</div>
    </Popup>
  );
}

/** A whole number with its unit. */
export const editNumber = (props: Num) => { openPopup(<NumberBox {...props} />); };
/** `save` tells itself when it did not work, and answers `false`. */
interface Num { title: string; value: number | null; unit: string; least: number; most?: number; note: string; save: (value: number) => Promise<unknown> }
function NumberBox({title, value: old, unit, least, most = Infinity, note, save}: Num) {
  const [value, setValue] = useState(old === null ? '' : String(old)), close = useClose(), [busy, run] = useBusy(), n = Number(value), ready = value !== '' && n >= least && n <= most && n !== old;
  const go = () => { if (ready) void run(async () => { if (await save(n).catch(() => false) !== false) close(); }); };
  return (
    <Popup title={title} action={<Btn kind="main" disabled={!ready || busy} onClick={go}>保存</Btn>}>
      <div className="pb-2">
        <div className="relative"><input className="field pr-10" value={value} inputMode="numeric" maxLength={6} aria-label={title} autoFocus onChange={e => setValue(e.target.value.replace(/\D/g, ''))} onKeyDown={e => { if (e.key === 'Enter') go(); }} />
          <span className="dim pointer-events-none absolute top-1/2 right-4 -translate-y-1/2">{unit}</span></div>
        <p className="words pt-2">{note}</p>
      </div>
    </Popup>
  );
}

/** Choosing one of a few in a popup; the choice is the action. `again`: the one that asks further, also when it is chosen already. */
export function pickOne<T extends string | number>(props: {again?: T; title: string; value: T | null; list: Array<{value: T; name: string; sub?: string; lead?: React.ReactNode}>; inset?: number; note?: string; done: (value: T) => Promise<unknown> | void}) { openPopup(<OneOf {...props} />); }
function OneOf<T extends string | number>({again, title, value, list, inset, note, done}: Parameters<typeof pickOne<T>>[0]) {
  const close = useClose(), [picked, setPicked] = useState(value), [busy, run] = useBusy();
  // The tick moves at once; when it has to be saved first, the popup stays until it is.
  const pick = (next: T) => {
    if (next === again) { close(); done(next); return; }
    if (next === value) return close();
    void run(async () => {
      setPicked(next);
      const work = done(next);
      if (!work) return close();
      if (await work.catch(() => false) === false) setPicked(value); else close();
    });
  };
  return <Popup title={title}><div className="pb-2" aria-busy={busy}><Card inset={inset}>{list.map(x => <Row s key={x.value} lead={x.lead} t={x.name} sub={x.sub} right={x.value === picked ? <Chosen /> : null} onClick={() => pick(x.value)} />)}</Card>{note ? <p className="dim px-3 pt-3 text-[13px]">{note}</p> : null}</div></Popup>;
}
