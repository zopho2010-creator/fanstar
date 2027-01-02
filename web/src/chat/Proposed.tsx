import type {ReactNode} from 'react';
import {Btn} from '@/ui/parts';

/** What a Bot proposes, below its reply or among what waits for me: what it is, one button that does it, a look at it first, or no. */
export function Proposed({head, lead, title, sub, children, yes, ready = true, busy, accept, edit, ignore}: {head?: ReactNode; lead: ReactNode; title: string; sub?: string; children?: ReactNode; yes: string; ready?: boolean; busy: boolean; accept: () => void; edit: () => void; ignore: () => void}) {
  return (
    <section className="ask" aria-label={title}>
      {head}
      <div className="flex items-center gap-2.5 px-1">
        {lead}
        <div className="min-w-0 flex-1"><b>{title}</b>{sub ? <p className="mt-0.5">{sub}</p> : null}</div>
      </div>
      {children}
      <div className="mt-3.5 flex flex-wrap gap-2">
        <Btn kind="main" size="sm" disabled={busy || !ready} onClick={accept}>{yes}</Btn>
        <Btn size="sm" disabled={busy} onClick={edit}>编辑后{yes}</Btn>
        <Btn kind="text" size="sm" disabled={busy} onClick={ignore}>忽略</Btn>
      </div>
    </section>
  );
}
