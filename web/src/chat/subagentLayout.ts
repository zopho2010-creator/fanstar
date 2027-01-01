import type {RunPart, StepBody} from '@/protocol';

// Pure helpers for grouping the steps of sub-agents in a reply or where a run is shown in full.

export type SubagentState = 'running' | 'done' | 'failed';

export interface SubagentGroup {
  /** The parent toolCallId (shared by every child step's `parent` field). */
  key: string;
  /** The launching step itself, when the Harness included its `id`. */
  parentPart: (RunPart & {body: StepBody}) | null;
  /** Child steps belonging to this sub-agent, in original order. */
  children: Array<RunPart & {body: StepBody}>;
  /** First `pos` where this sub-agent appears in the run (used to keep timeline order). */
  firstPos: number;
  title: string;
  state: SubagentState;
  stepCount: number;
}

export type RunEntry =
  | {kind: 'part'; key: string; part: RunPart}
  | {kind: 'subagent'; key: string; group: SubagentGroup};

function isStepPart(part: RunPart): part is RunPart & {body: StepBody} {
  return part.body.kind === 'step';
}

function shortKey(key: string): string {
  const clean = key.trim();
  return clean.length > 10 ? `${clean.slice(0, 6)}…` : clean;
}

function deriveState(parent: StepBody | null, children: Array<{body: StepBody}>, live: boolean): SubagentState {
  if (parent?.status === 'failed' || children.some(c => c.body.status === 'failed')) return 'failed';
  if (live && (parent?.status === 'running' || children.some(c => c.body.status === 'running'))) return 'running';
  return 'done';
}

export function subagentStatusText(group: Pick<SubagentGroup, 'state' | 'stepCount'>): string {
  if (group.state === 'failed') return '失败';
  if (group.stepCount > 0) return `${group.stepCount} 步`;
  if (group.state === 'running') return '运行中';
  return '已完成';
}

export function layoutSubagents(parts: RunPart[], live: boolean): SubagentGroup[] {
  const byId = new Map<string, RunPart & {body: StepBody}>();
  const childMap = new Map<string, Array<RunPart & {body: StepBody}>>();
  const orderKeys: string[] = [];

  for (const part of parts) {
    if (!isStepPart(part)) continue;
    const stepId = part.body.id?.trim();
    if (stepId && !byId.has(stepId)) byId.set(stepId, part);
    const parentId = part.body.parent?.trim();
    if (!parentId) continue;
    let bucket = childMap.get(parentId);
    if (!bucket) {
      bucket = [];
      childMap.set(parentId, bucket);
      orderKeys.push(parentId);
    }
    bucket.push(part);
  }

  return orderKeys.map(key => {
    const parentPart = byId.get(key) ?? null;
    const children = childMap.get(key) ?? [];
    const firstPos = parentPart ? Math.min(parentPart.pos, children[0]?.pos ?? parentPart.pos) : (children[0]?.pos ?? 0);
    const rawTitle = parentPart?.body.title?.trim() || '';
    const title = rawTitle || (children.length ? `子代理任务（${shortKey(key)}）` : '子代理任务');
    const state = deriveState(parentPart?.body ?? null, children, live);
    return {key, parentPart, children, firstPos, title, state, stepCount: children.length};
  });
}

/** Rebuilds the timeline of a run with each sub-agent's parent and child steps folded into one entry. */
export function buildRunEntries(parts: RunPart[], live: boolean): RunEntry[] {
  const groups = layoutSubagents(parts, live);
  if (!groups.length) return parts.map(part => ({kind: 'part', key: `p:${part.pos}`, part}));

  const groupByParentPos = new Map<number, SubagentGroup>();
  const groupByFirstChildPos = new Map<number, SubagentGroup>();
  const consumed = new Set<number>();

  for (const group of groups) {
    if (group.parentPart) {
      groupByParentPos.set(group.parentPart.pos, group);
      consumed.add(group.parentPart.pos);
    } else if (group.children.length) {
      groupByFirstChildPos.set(group.children[0].pos, group);
    }
    for (const child of group.children) consumed.add(child.pos);
  }

  const entries: RunEntry[] = [];
  for (const part of parts) {
    const asParent = groupByParentPos.get(part.pos);
    if (asParent) {
      entries.push({kind: 'subagent', key: `sa:${asParent.key}`, group: asParent});
      continue;
    }
    const asFirstChild = groupByFirstChildPos.get(part.pos);
    if (asFirstChild) {
      entries.push({kind: 'subagent', key: `sa:${asFirstChild.key}`, group: asFirstChild});
      continue;
    }
    if (consumed.has(part.pos)) continue;
    entries.push({kind: 'part', key: `p:${part.pos}`, part});
  }
  return entries;
}
