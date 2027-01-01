import {useEffect} from 'react';
import {Link} from 'react-router-dom';
import {Brain, FoldVertical, ListChecks, MessageSquareText, ShieldQuestion, TriangleAlert, Wrench} from 'lucide-react';
import {answered} from '@/chat/AskCard';
import {lasting} from '@/chat/steps';
import {lastLine, stepText} from '@/sync/deeds';
import {buildRunEntries} from '@/chat/subagentLayout';
import {openStepPopup} from '@/chat/StepPopup';
import {STEP_ICONS, SubagentCard} from '@/chat/Subagents';
import {copy} from '@/lib/clipboard';
import {useLoad} from '@/lib/load';
import {moment} from '@/lib/time';
import type {Run, RunPart} from '@/protocol';
import {active, askTitle, fileName, PERMISSIONS, shrunk, whyOf} from '@/sync/select';
import {Pending} from '@/ui/Pending';
import {Empty, Row, Sq} from '@/ui/parts';
import {openPopup, Popup} from '@/ui/popups';
import {Fact} from './parts';
import {Told, type RecordData} from './RunRecord';
import {nameIn, STATES, type Named} from './who';

const RUNS = '/admin/runs';
interface Whole extends Named { run: Run; chat_id: string; parts: RunPart[]; record: RecordData }
/** All of one run: every step and thought, and what the Bot was told. `link`: a way to the chat it was in; `brief`: only what it did. */
export function RunView({id, link, brief}: {id: string; link?: boolean; brief?: boolean}) {
  const {data, error, reload} = useLoad<Whole>(`${RUNS}/${id}`), live = data && active(data.run);
  useEffect(() => { if (!live) return; const timer = setInterval(() => void reload(), 5000); return () => clearInterval(timer); }, [live, reload]);
  if (!data) return <Pending of={{error, reload}} />;
  const {run, parts, record} = data;
  return (
    <>
      <div className="flex flex-col">
        {buildRunEntries(parts, Boolean(live)).map(entry => (entry.kind === 'subagent'
          ? <SubagentCard key={entry.key} run={id} group={entry.group} from={RUNS} defaultOpen={entry.group.state !== 'done'} />
          : <One key={entry.key} run={id} part={entry.part} />))}
      </div>
      {parts.length ? null : <Empty>{live ? '刚开始' : '无步骤记录'}</Empty>}
      {brief ? null : <div className="mt-2 border-t border-line px-2.5 pt-2">
        <Fact name="状态"><span className={run.state === 'failed' || run.state === 'unknown' ? 'bad' : ''}>{run.state === 'failed' ? whyOf(run.reason) : STATES[run.state]}</span></Fact>
        <Fact name="Bot">{nameIn(data, run.bot_id)}</Fact>
        <Fact name="发起人">{nameIn(data, run.requested_by)}，{moment(run.created_at)}</Fact>
        <Fact name="用时">{lasting((run.ended_at ?? Date.now()) - run.created_at)}</Fact>
        <Fact name="模型">{[run.model ?? '默认模型', run.effort].filter(Boolean).join('，')}</Fact>
        <Fact name="权限">{PERMISSIONS[run.permission]?.[0]}</Fact>
        <Told data={record} />
        <Fact name="编号"><button type="button" className="tap underline" onClick={() => void copy(id)}>{id}</button></Fact>
        {link ? <Fact name="聊天"><Link className="tap underline" to={`/admin/chats?user=${run.requested_by}&chat=${data.chat_id}&run=${id}`}>查看</Link></Fact> : null}
      </div>}
    </>
  );
}

function One({run, part: {pos, body}}: {run: string; part: RunPart}) {
  switch (body.kind) {
    case 'step': {
      const opens = body.output || body.diffs?.length || body.more, state = body.status === 'running' ? <span className="tint">进行中</span> : body.status === 'failed' ? <span className="bad">未成功</span> : null;
      return <Row s lead={<Sq icon={STEP_ICONS[body.tool] ?? Wrench} />} t={stepText(body)} sub={body.paths.length > 1 ? body.paths.map(fileName).join('、') : lastLine(body)} right={state} onClick={opens ? () => openStepPopup(run, pos, body, RUNS) : undefined} />;
    }
    case 'thought': return <Row s lead={<Sq icon={Brain} />} t="思考" sub={body.text.replace(/\s+/g, ' ')} onClick={() => openPopup(<Popup title="思考" width={640}><p className="pb-2 whitespace-pre-wrap">{body.text}</p></Popup>)} />;
    case 'text': return body.text.trim() ? <Row s lead={<Sq icon={MessageSquareText} />} t="回复" sub={body.text.replace(/\s+/g, ' ')} /> : null;
    case 'plan': return body.items.length ? <Row s wrap lead={<Sq icon={ListChecks} />} t={`计划，${body.items.filter(i => i.state === 'done').length}/${body.items.length}`} sub={body.items.map(i => i.text).join('、')} /> : null;
    case 'notice': return <Row s wrap lead={<Sq icon={body.code === 'compacted' ? FoldVertical : TriangleAlert} />} t={body.text} right={shrunk(body)} />;
    case 'ask': return <Row s lead={<Sq icon={ShieldQuestion} />} t={body.answer || body.closed ? answered(body) : askTitle(body)} sub={body.detail === askTitle(body) ? undefined : body.detail} right={body.answer || body.closed ? null : <span className="warn">待确认</span>} />;
  }
}
