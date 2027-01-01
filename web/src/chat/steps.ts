import type {RunPart, StepBody} from '@/protocol';

export function lasting(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000)), m = Math.floor(s / 60);
  return s < 60 ? `${s} 秒` : m < 60 ? `${m} 分${s % 60 ? ` ${s % 60} 秒` : '钟'}` : `${Math.floor(m / 60)} 小时${m % 60 ? ` ${m % 60} 分` : ''}`;
}
export const editedFiles = (parts: RunPart[]) => [...new Set(parts.flatMap(({body}) => (body.kind === 'step' && body.tool === 'edit' && body.status === 'done' ? body.paths : [])))];
/** What had been left running, when the run is about its end. */
export const backgroundOf = (parts: RunPart[]) => parts.find((p): p is RunPart & {body: StepBody} => p.body.kind === 'step' && p.body.tool === 'background')?.body;
/** 6 步，改了 4 个文件，3 分 12 秒. `more`: what else it did, before the time. */
export function summary(parts: RunPart[], ms: number | null, more = ''): string {
  const steps = parts.filter(p => p.body.kind === 'step' && p.body.tool !== 'background').length, files = editedFiles(parts).length;
  const shorter = parts.filter(({body}) => body.kind === 'notice' && body.code === 'compacted' && (body.status ? body.status === 'done' : body.text.includes('已压缩'))).length;
  return [steps && `${steps} 步`, files && `改了 ${files} 个文件`, shorter && `压缩 ${shorter} 次`, more, ms !== null && lasting(ms)].filter(Boolean).join('，');
}
