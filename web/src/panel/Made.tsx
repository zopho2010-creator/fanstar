import {useMemo} from 'react';
import {useNavigate} from 'react-router-dom';
import {useHasSide} from '@/lib/media';
import type {Change, Draft} from '@/protocol';
import {useHome} from '@/sync/select';
import {type Chat} from '@/sync/store';
import {Btn} from '@/ui/parts';
import {AppIcon} from './AppIcon';
import {placePath} from './Panel';
import {changeText, undoChanges} from './values';

/** Below an answer: what the Bot did to the sidebar, one line for each component, and components it made. */
export function MadeByRun({chat, run}: {chat: Chat; run: string}) {
  const go = useNavigate(), home = useHome(chat), beside = useHasSide();
  const places = useMemo(() => {
    const out = new Map<string, Change[]>();
    for (const c of Object.values(chat.changes)) if (c.run_id === run && c.by_kind === 'bot') out.set(c.placement_id, [...(out.get(c.placement_id) ?? []), c]);
    return [...out];
  }, [chat.changes, run]);
  const drafts = useMemo(() => Object.values(chat.drafts).filter(d => d.run_id === run).sort((a, b) => a.created_at - b.created_at), [chat.drafts, run]);
  return (
    <>
      {places.map(([id, changes]) => {
        const p = home.placements[id], left = changes.filter(c => !c.undone), sum = (what: 'added' | 'changed' | 'removed') => (left.length ? left : changes).reduce((n, c) => n + c[what], 0);
        if (!p) return null;
        return (
          <div key={id} className="link">
            <button type="button" className="tap flex min-w-0 items-center gap-2" onClick={() => go(placePath(chat, p, beside))}><AppIcon of={p} size={20} /><span className="cut">在{p.name}里{changeText({added: sum('added'), changed: sum('changed'), removed: sum('removed')})}</span></button>
            {left.length ? <button type="button" className="tap tint flex-none font-medium" onClick={() => void undoChanges(left.map(c => c.id))}>撤销</button> : <span className="dim flex-none">已撤销</span>}
          </div>
        );
      })}
      {/* Only the last one of a component counts; those before were steps on the way. */}
      {drafts.filter((d, k) => !drafts.slice(k + 1).some(x => x.name === d.name)).map(d => {
        const placed = taken(home, d), open = () => go(placed ? placePath(chat, placed, beside) : `/chat/${chat.id}/d/${d.id}`);
        return (
          <div key={d.id} className="card self-start" style={{width: 'min(320px, 100%)'}}>
            <div className="row"><button type="button" className="cover" aria-label={placed ? `打开${d.name}` : `预览${d.name}`} onClick={open} /><AppIcon of={d} size={40} />
              <span className="rm"><span className="t">{d.name}</span><span className="sub">{placed ? '已添加' : '预览中'}</span></span><Btn size="sm" kind="soft" onClick={open}>{placed ? '打开' : '预览'}</Btn></div>
          </div>
        );
      })}
    </>
  );
}
export const taken = (chat: Chat, d: Draft) => Object.values(chat.placements).find(p => p.hash === d.hash && p.component_id === d.component_id && !p.removed_at);
