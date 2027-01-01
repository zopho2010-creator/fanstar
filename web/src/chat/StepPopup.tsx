import {useMemo, useState} from 'react';
import {Copy} from 'lucide-react';
import {copy} from '@/lib/clipboard';
import {useLoad} from '@/lib/load';
import type {StepBody} from '@/protocol';
import {commandOf, isCommand, outputOf, stepText} from '@/sync/deeds';
import {countText} from '@/sync/select';
import {Ic} from '@/ui/parts';
import {openPopup, Popup} from '@/ui/popups';
import {DiffView} from './DiffView';
import {lasting} from './steps';

/** What a step did: its command, its changes and all it gave out, loaded when it is opened. `from`: where runs are read, for administrators. */
export function openStepPopup(run: string, pos: number, body: StepBody, from?: string) {
  openPopup(<StepPopup run={run} pos={pos} body={body} from={from} />);
}
function StepPopup({run, pos, body, from = '/runs'}: {run: string; pos: number; body: StepBody; from?: string}) {
  const {data, error} = useLoad<StepBody>(body.more ? `${from}/${run}/steps/${pos}` : null), full = data ?? body, runs = isCommand(full);
  const output = outputOf(full), command = commandOf(full), short = full.cut?.includes('diffs');
  const state = [full.status === 'running' ? '进行中' : full.status === 'failed' ? <span key="f" className="bad">未成功</span> : null, full.took ? `用时 ${lasting(full.took)}` : null].filter(Boolean);
  return (
    <Popup title={runs ? '运行命令' : stepText(body)} width={760}>
      <div className="flex flex-col gap-4 pb-2">
        {runs && (full.about || state.length) ? <div className="px-1">{full.about ? <p className="font-medium">{full.about}</p> : null}{state.length ? <p className="dim small">{state[0]}{state[1] ? <>，{state[1]}</> : null}</p> : null}</div> : null}
        {error ? <p className="bad">{error.message}</p> : null}
        {runs ? <Block name="命令" {...command} few={5} /> : null}
        {full.diffs?.map(d => <div key={d.path}><div className="dim small pb-1">{d.path}</div><DiffView diff={d} /></div>)}
        {short ? <p className="dim small px-1">改动过长，仅保留前一部分</p> : null}
        {output.text ? <Block name="输出" {...output} few={12} /> : null}
      </div>
    </Popup>
  );
}

/** Text of a program. What is long is folded at first; what was not kept is said below it. */
export function Block({name, text, short, few}: {name: string; text: string; short: boolean; few: number}) {
  const lines = useMemo(() => text.split('\n'), [text]), [open, setOpen] = useState(false);
  // One line can be as long as many.
  const begin = lines.slice(0, few).join('\n').slice(0, few * 90), folds = text.length - begin.length > 90 || lines.length > few + 2;
  return (
    <section aria-label={name}>
      <div className="flex items-center gap-2 px-1 text-[13px]"><span className="font-medium">{name}</span><span className="dim flex-1">{lines.length > 1 ? `${lines.length} 行` : ''}</span><Ic icon={Copy} label={`复制${name}`} className="-my-1.5 -mr-2" onClick={() => void copy(text)} /></div>
      <div className="printed">
        <div className="code">{folds && !open ? begin : text}</div>
        {folds ? <button type="button" className="tap" aria-expanded={open} onClick={() => setOpen(!open)}>{open ? '收起' : '展开全部'}</button> : null}
        {short && (open || !folds) ? <p>{name}过长，仅保留前 {countText(text.length)}字</p> : null}
      </div>
    </section>
  );
}
