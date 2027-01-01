import {useEffect, useState} from 'react';
import {useNavigate} from 'react-router-dom';
import {ChevronDown, ChevronRight, ChevronUp, Circle, CircleCheck, CircleSlash, CircleStop, Ellipsis, FileCode, FoldVertical, Image, ImageOff, ShieldQuestion, Terminal, Wrench} from 'lucide-react';
import {apiUrl, useAuthMedia} from '@/api';
import {cn} from '@/lib/utils';
import type {Plan, Run, RunPart, StepBody} from '@/protocol';
import {doingOf, stepText, taskName} from '@/sync/deeds';
import {active, fileName, shrunk} from '@/sync/select';
import type {Chat} from '@/sync/store';
import {UsedSkills} from '@/library/KeepSkill';
import {savedText, Used, useSaved} from '@/memory/Used';
import {viewPictures} from '@/ui/viewer';
import type {Remark} from './answer';
import {useChanges} from './changes';
import {Count} from './ChangesPage';
import {buildRunEntries, type SubagentGroup} from './subagentLayout';
import {backgroundOf, lasting, summary} from './steps';
import {openStepPopup} from './StepPopup';
import {openSubagent, STEP_ICONS} from './Subagents';
import {useNow, WaitingLine} from './waiting';

/** So many steps are listed at first. */
const FEW = 8;
/** A step that took less says nothing about how long. */
const WORTH = 5000;

/** What a run did, above what it says. Folds up by itself when it is done. Somebody who says something in between splits the run into
 *  several messages: each has a card with its own steps, and the last one (`last`) has the plan and tells how it goes. */
export function TaskCard({chat, run, parts, remarks, say, plan, last, offline, asking}: {chat: Chat; run: Run; parts: RunPart[]; remarks: Remark[]; say: (text: string) => React.ReactNode; plan?: Plan; last: boolean; offline: boolean; asking: boolean}) {
  const live = last && active(run), background = backgroundOf(parts), saved = useSaved(chat, run.id);
  const entries = buildRunEntries(parts, live), agents = entries.flatMap(e => (e.kind === 'subagent' ? [e.group] : []));
  const steps = entries.flatMap(e => (e.kind === 'part' && isShown(e.part) ? [e.part] : []));
  const [chosen, choose] = useState<boolean | null>(null), open = chosen ?? (live && Boolean(plan?.items.length || agents.length));
  // Whoever did not touch it finds it folded when the work is done.
  useEffect(() => { if (!live) choose(null); }, [live]);
  return (
    <div className="job">
      <button type="button" className="jobhead" aria-expanded={open} onClick={() => choose(!open)}>
        <HeadIcon run={run} last={last} asking={asking} ended={Boolean(background)} />
        <span className="rm">
          <span className="t">{live ? <Doing run={run} parts={parts} offline={offline} asking={asking} /> : !last ? '已执行' : run.state !== 'done' ? (run.state === 'stopped' ? '已停止' : '未完成') : background ? '后台任务已结束' : '已完成'}</span>
          <span className="sub">{background && !live ? [background.title && taskName(background.title), background.took && lasting(background.took)].filter(Boolean).join('，') || summary(parts, tookOf(run)) : live ? <Since run={run} parts={parts} /> : summary(parts, last ? tookOf(run) : null, last && saved ? savedText(saved) : '').replaceAll(' ', '\u00a0')}</span>
        </span>
        {open ? <ChevronUp className="i dim" /> : <ChevronDown className="i dim" />}
      </button>
      {open ? <Inside chat={chat} run={run} live={live} plan={plan} agents={agents} steps={steps} remarks={remarks} say={say} parts={parts} last={last} /> : live && remarks.length ? <div className="jobpart"><div className="jobsaid">{say(remarks.at(-1)!.text)}</div></div> : null}
      {live && run.reason === 'stalled' && !offline && !run.stop_requested ? <div className="jobpart small warn">已 30 分钟无进展，可以继续等待或停止</div> : null}
    </div>
  );
}

const tookOf = (run: Run) => (run.ended_at ?? run.progress_at ?? run.created_at) - run.created_at;
const isShown = ({body}: RunPart) => (body.kind === 'step' && body.tool !== 'background') || (body.kind === 'notice' && body.code === 'compacted');

function HeadIcon({run, last, asking, ended}: {run: Run; last: boolean; asking: boolean; ended: boolean}) {
  if (!last) return <CircleCheck className="i good" />;
  if (asking) return <ShieldQuestion className="i warn" />;
  if (active(run)) return <i className="live" />;
  // That something ended does not say how: the answer below does.
  if (ended && run.state === 'done') return <Terminal className="i dim" />;
  return run.state === 'done' ? <CircleCheck className="i good" /> : run.state === 'stopped' ? <CircleStop className="i dim" /> : <CircleSlash className="i bad" />;
}

/** What it does now; while nobody can say, a line the administrator wrote. */
function Doing({run, parts, offline, asking}: {run: Run; parts: RunPart[]; offline: boolean; asking: boolean}) {
  if (offline) return run.stop_requested ? '已请求停止，电脑恢复连接后生效' : '电脑已离线，恢复连接后继续显示';
  if (run.stop_requested) return '正在停止';
  if (asking) return '等待确认';
  if (run.state === 'waiting') return '已收到，即将继续';
  return doingOf(parts) ?? (parts.at(-1)?.body.kind === 'text' ? '正在回复' : <WaitingLine began={run.created_at} />);
}
function Since({run, parts}: {run: Run; parts: RunPart[]}) {
  const now = useNow(true), n = parts.filter(p => p.body.kind === 'step' && p.body.tool !== 'background').length;
  return [n && `第 ${n} 步`, `已 ${lasting(now - run.created_at)}`].filter(Boolean).join('，');
}

function Inside({chat, run, live, plan, agents, steps, remarks, say, parts, last}: {chat: Chat; run: Run; live: boolean; plan?: Plan; agents: SubagentGroup[]; steps: RunPart[]; remarks: Remark[]; say: (text: string) => React.ReactNode; parts: RunPart[]; last: boolean}) {
  const items = plan?.items ?? [], done = items.filter(i => i.state === 'done').length, now = useNow(live && agents.length > 0);
  // While it works the plan and the helpers matter, afterwards what was done.
  const brief = live && (items.length > 0 || agents.length > 0);
  const [planned, showPlan] = useState<boolean | null>(null), [listed, showSteps] = useState<boolean | null>(null), [all, showAll] = useState(false);
  const planOpen = planned ?? live, stepsOpen = !brief || (listed ?? false);
  const shown = all || steps.length <= FEW + 1 ? steps : live ? steps.slice(-FEW) : steps.slice(0, FEW), rest = steps.length - shown.length;
  // What it said stands where it said it; what belongs to steps that are not listed waits with them.
  const near = (pos: number) => !rest || (live ? pos > steps[rest - 1].pos : pos < steps[FEW].pos), course = [...shown, ...remarks.filter(r => near(r.pos))].sort((a, b) => a.pos - b.pos);
  const more = rest ? <button type="button" className="jobrow tap dim" onClick={() => showAll(true)}><Ellipsis className="i" /><span className="cut">{live ? '之前' : '其余'} {rest} 步</span></button> : null;
  return (
    <>
      {items.length ? (
        <div className="jobpart">
          <Fold open={planOpen} onClick={() => showPlan(!planOpen)} icon={!live && done === items.length}>计划，{done === items.length ? `${done} 项全部完成` : `${done}/${items.length}`}</Fold>
          {planOpen ? items.map((item, k) => (
            <div key={k} className={cn('jobrow', item.state === 'open' && 'dim', item.state === 'doing' && live && 'font-medium')}>
              {item.state === 'done' ? <CircleCheck className="i good" /> : item.state === 'doing' && live ? <i className="live" /> : <Circle className="i dim" />}<span className="wraps">{item.text}</span>
            </div>
          )) : null}
        </div>
      ) : null}
      {agents.length ? (
        <div className="jobpart">
          <div className="jobname">子代理</div>
          {agents.map(group => (
            <button key={group.key} type="button" className="jobrow tap" onClick={() => openSubagent(run.id, group)}>
              {group.state === 'running' ? <i className="live" /> : group.state === 'failed' ? <CircleSlash className="i bad" /> : <CircleCheck className="i good" />}
              <span className="cut flex-1">{group.title}</span><span className="dim small flex-none">{agentTook(group, now) ?? `${group.stepCount} 步`}</span>
            </button>
          ))}
        </div>
      ) : null}
      <Changes chat={chat.id} bot={run.bot_id} run={run.id} parts={parts} />
      {course.length ? <div className="jobpart">
        {brief ? <Fold open={stepsOpen} onClick={() => showSteps(!stepsOpen)}>步骤，{steps.length}</Fold> : <div className="jobname">{steps.length ? `步骤，${steps.length}` : '过程'}</div>}
        {stepsOpen ? <>{live ? more : null}{course.map(one => ('text' in one ? <div key={one.pos} className="jobsaid">{say(one.text)}</div> : <Step key={one.pos} run={run.id} part={one} />))}{live ? null : more}</> : remarks.length ? <div className="jobsaid">{say(remarks.at(-1)!.text)}</div> : null}
      </div> : null}
      {last ? <Used chat={chat} run={run.id} /> : null}
      {live ? null : <UsedSkills run={run} parts={parts} />}
    </>
  );
}
/** The files it changed; one opens the page that goes through all of them. */
function Changes({chat, bot, run, parts}: {chat: string; bot: string; run: string; parts: RunPart[]}) {
  const go = useNavigate(), {files} = useChanges(run, parts);
  return files.length ? (
    <div className="jobpart">
      <div className="jobname">改动，{files.length} 个文件</div>
      {files.map(f => (
        <button key={f.path} type="button" className="jobrow tap" onClick={() => go(`/chat/${chat}/changes/${bot}?${new URLSearchParams({run, path: f.path})}`)}>
          <FileCode className="i dim" /><span className="cut flex-1">{fileName(f.path)}</span><span className="small flex flex-none gap-1.5"><Count file={f} /></span><ChevronRight className="i dim" />
        </button>
      ))}
    </div>
  ) : null;
}
const agentTook = ({parentPart: p, state}: SubagentGroup, now: number) => (p?.body.took != null ? lasting(p.body.took) : p?.body.at && state === 'running' ? lasting(now - p.body.at) : undefined);

function Fold({open, onClick, icon, children}: {open: boolean; onClick: () => void; icon?: boolean; children: React.ReactNode}) {
  const Arrow = open ? ChevronUp : ChevronDown;
  return <button type="button" className={cn('jobrow tap', !icon && 'dim')} aria-expanded={open} onClick={onClick}>{icon ? <CircleCheck className="i good" /> : null}<span className="cut flex-1">{children}</span><Arrow className="i dim" /></button>;
}

function Step({run, part: {pos, body}}: {run: string; part: RunPart}) {
  if (body.kind === 'notice') return <div className="jobrow"><FoldVertical className="i dim" /><span className="wraps flex-1">{body.text}</span>{body.status === 'running' ? <span className="dim small flex-none">进行中</span> : <span className="dim small flex-none tabular-nums">{shrunk(body)}</span>}</div>;
  if (body.kind !== 'step') return null;
  const opens = body.output || body.diffs?.length || body.more, Icon = body.pictures?.length ? Image : STEP_ICONS[body.tool] ?? Wrench;
  const inner = <><Icon className="i dim" /><span className="cut flex-1">{stepText(body)}</span><StepState body={body} /></>;
  return (
    <>
      {opens ? <button type="button" className="jobrow tap" onClick={() => openStepPopup(run, pos, body)}>{inner}</button> : <div className="jobrow">{inner}</div>}
      {body.pictures?.length ? <div className="flex flex-wrap gap-2 pb-2 pl-[30px]">{body.pictures.map((p, n) => <Looked key={p.held} src={apiUrl(`/runs/${run}/steps/${pos}/pictures/${n}`)} width={p.width} height={p.height} name={stepText(body)} />)}</div> : null}
    </>
  );
}
const StepState = ({body}: {body: StepBody}) => (body.status === 'running' ? <span className="dim small flex-none">进行中</span> : body.status === 'failed' ? <span className="bad small flex-none">未成功</span>
  : (body.took ?? 0) >= WORTH ? <span className="dim small flex-none">{lasting(body.took!)}</span> : null);

/** A picture a step looked at. It is on the computer of the Bot, so it may not be there. */
function Looked({src, width, height, name}: {src: string; width: number; height: number; name: string}) {
  const [gone, setGone] = useState(false), here = useAuthMedia(src), scale = Math.min(1, 172 / width, 172 / height);
  const size = {width: Math.max(44, Math.round(width * scale)), height: Math.max(44, Math.round(height * scale))};
  if (gone) return <span className="flex items-center gap-1.5 text-[13px] text-ink2"><ImageOff className="i" />图片在电脑上，目前无法显示</span>;
  const open = () => void viewPictures([{src, name, width, height}]);
  return <button type="button" aria-label={`查看图片 ${name}`} onClick={open}><img className="rounded-[10px] bg-fill object-cover" src={here ?? undefined} alt={name} loading="lazy" style={size} onError={() => setGone(true)} /></button>;
}
