import {ChevronDown, ChevronUp} from 'lucide-react';
import {useState} from 'react';
import type {Behind as Task} from '@/protocol';
import {taskName, taskOf} from '@/sync/deeds';
import {openPopup, Popup} from '@/ui/popups';
import {Block} from './StepPopup';
import {lasting} from './steps';
import {useNow} from './waiting';

/** What a Bot left running when it had answered, below its last answer: one line for each, and the whole command when it is opened. */
export function Behind({tasks}: {tasks: Task[]}) {
  const now = useNow(true), [open, setOpen] = useState(false);
  const line = (t: Task, one: boolean) => {
    const name = taskName(t.name), all = taskOf(t.name), inside = <>{one ? <i className="live" /> : null}<span className="truncate">{one ? '后台运行：' : ''}{name}</span><span className="flex-none">{lasting(now - t.at)}</span></>;
    const look = one ? 'behind' : 'behind pl-8';
    return all.text && (all.short || all.text !== name) ? <button key={t.id} type="button" className={look} onClick={() => openPopup(<Popup title="后台运行"><div className="pb-2"><Block name="命令" {...all} few={12} /></div></Popup>)}>{inside}</button> : <div key={t.id} className={look}>{inside}</div>;
  };
  if (tasks.length === 1) return line(tasks[0], true);
  return (
    <>
      <button type="button" className="behind" aria-expanded={open} onClick={() => setOpen(!open)}><i className="live" />后台运行：{tasks.length} 项{open ? <ChevronUp className="i" /> : <ChevronDown className="i" />}</button>
      {open ? tasks.map(t => line(t, false)) : null}
    </>
  );
}
