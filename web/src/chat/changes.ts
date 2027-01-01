import {useEffect, useMemo, useState} from 'react';
import {api, type ApiError} from '@/api';
import type {Diff, RunPart, StepBody} from '@/protocol';
import {linesOf} from './DiffView';

export interface Changed { path: string; added: number | null; removed: number | null }

/** What one reply changed, from its steps: so it also works in a folder without Git and stays right when the files change later. */
export function useChanges(run: string, parts: RunPart[] | undefined) {
  const [full, setFull] = useState<Record<number, StepBody>>({}), [wrong, setWrong] = useState('');
  const steps = useMemo(() => (parts ?? []).flatMap(p => (p.body.kind === 'step' && p.body.tool === 'edit' && p.body.status === 'done' ? [{pos: p.pos, body: full[p.pos] ?? p.body}] : [])), [parts, full]);
  const missing = steps.filter(x => x.body.more && !full[x.pos]).map(x => x.pos).join();
  useEffect(() => {
    if (!missing) return;
    let on = true;
    void Promise.all(missing.split(',').map(async pos => [pos, {...await api<StepBody>('GET', `/runs/${run}/steps/${pos}`), more: false}] as const)).then(got => { if (on) setFull(old => ({...old, ...Object.fromEntries(got)})); }, (error: ApiError) => { if (on) setWrong(error.message); });
    return () => { on = false; };
  }, [missing, run]);
  // Several edits of one file become one: from what it was first to what it was last, when they fit together.
  return useMemo(() => {
    const diffs = new Map<string, Diff[]>();
    for (const {body} of steps) for (const d of body.diffs ?? []) {
      const list = diffs.get(d.path) ?? [], last = list.at(-1);
      if (last && last.new === d.old) list[list.length - 1] = {...last, new: d.new}; else list.push(d);
      diffs.set(d.path, list);
    }
    const files = [...diffs].map(([path, list]): Changed => { const lines = list.flatMap(linesOf); return {path, added: lines.filter(l => l[0] === 'a').length, removed: lines.filter(l => l[0] === 'd').length}; });
    for (const path of new Set(steps.flatMap(x => x.body.paths))) if (![...diffs.keys()].some(p => p.toLowerCase() === path.toLowerCase())) files.push({path, added: null, removed: null});
    return {files, diffs, loading: Boolean(missing) && !wrong, wrong};
  }, [steps, missing, wrong]);
}
