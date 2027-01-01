import {useState} from 'react';
import {Bot, Brain, ChevronDown, ChevronRight, FileSearch, Pencil, Search, Terminal, Trash2, Globe, Wrench, type LucideIcon} from 'lucide-react';
import {fileName} from '@/sync/select';
import {Row, Sq} from '@/ui/parts';
import {openPopup, Popup} from '@/ui/popups';
import {lastLine, stepText} from '@/sync/deeds';
import {openStepPopup} from './StepPopup';
import {subagentStatusText, type SubagentGroup} from './subagentLayout';

export const STEP_ICONS: Record<string, LucideIcon> = {
  read: FileSearch,
  edit: Pencil,
  delete: Trash2,
  search: Search,
  execute: Terminal,
  fetch: Globe,
  think: Brain,
};

function StateText({group}: {group: SubagentGroup}) {
  const label = subagentStatusText(group);
  const cls = group.state === 'failed' ? 'bad' : group.state === 'running' ? 'tint' : 'dim';
  return <span className={`small flex-none ${cls}`}>{label}</span>;
}

const reports = ({parentPart: p}: SubagentGroup) => Boolean(p?.body.output || p?.body.diffs?.length || p?.body.more);

/** What a sub-agent did, and what it reported. */
function SubagentSteps({run, group, from}: {run: string; group: SubagentGroup; from?: string}) {
  const parent = group.parentPart, hasReport = reports(group);
  return (
    <>
      {group.children.map(child => {
        const opens = Boolean(child.body.output || child.body.diffs?.length || child.body.more);
        const state = child.body.status === 'running'
          ? <span className="tint small">进行中</span>
          : child.body.status === 'failed'
            ? <span className="bad small">失败</span>
            : null;
        return (
          <Row
            s
            key={child.pos}
            lead={<Sq icon={STEP_ICONS[child.body.tool] ?? Wrench} />}
            t={stepText(child.body)}
            sub={child.body.paths.length > 1 ? child.body.paths.map(fileName).join('、') : lastLine(child.body)}
            right={state}
            onClick={opens ? () => openStepPopup(run, child.pos, child.body, from) : undefined}
          />
        );
      })}
      {hasReport && parent ? (
        <Row
          s
          lead={<Sq icon={Wrench} />}
          t="查看结果"
          sub={lastLine(parent.body)}
          onClick={() => openStepPopup(run, parent.pos, parent.body, from)}
        />
      ) : null}
    </>
  );
}
export function openSubagent(run: string, group: SubagentGroup) {
  openPopup(<Popup title={group.title} width={640}><div className="card mb-3">{group.children.length || reports(group) ? <SubagentSteps run={run} group={group} /> : <p className="dim p-3">刚开始</p>}</div></Popup>);
}

/** Collapsible card representing a single sub-agent and its child steps, where a run is shown in full. */
export function SubagentCard({run, group, defaultOpen, from}: {run: string; group: SubagentGroup; defaultOpen: boolean; from?: string}) {
  const [open, setOpen] = useState(defaultOpen);
  const hasReport = reports(group);
  const canToggle = group.children.length > 0 || hasReport;
  return (
    <div className="card">
      <button
        type="button"
        className="row tap w-full"
        aria-expanded={canToggle ? open : undefined}
        onClick={canToggle ? () => setOpen(v => !v) : undefined}
      >
        <Sq icon={Bot} />
        <span className="cut flex-1 font-medium">{group.title}</span>
        <StateText group={group} />
        {canToggle ? (open ? <ChevronDown className="i dim flex-none" /> : <ChevronRight className="i dim flex-none" />) : null}
      </button>
      {open && canToggle ? (
        <div className="border-t border-[var(--line)] pl-3">
          <SubagentSteps run={run} group={group} from={from} />
        </div>
      ) : null}
    </div>
  );
}
