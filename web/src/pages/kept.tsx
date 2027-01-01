import {useEffect, useRef, type ReactNode} from 'react';
import {Check, Copy} from 'lucide-react';
import {api} from '@/api';
import {copy} from '@/lib/clipboard';
import {useLoad} from '@/lib/load';
import {refreshSite} from '@/lib/site';
import {cn} from '@/lib/utils';
import {StarRing} from '@/ui/Mark';
import {Btn} from '@/ui/parts';
import {attempt} from '@/ui/popups';
import {Qr} from '@/ui/Qr';

// Where somebody's own computer is the server, a program looks after it (server/). The first steps and the page of the
// administrator show the same of it.

export type Job = 'backup' | 'restore' | 'update' | 'sign_in' | 'open';
export interface Backup { name: string; at: number; size: number }
export interface Kept {
  name: string; version: string | null; newer: string | null; checked: boolean; address: string | null;
  tailscale: {installed: boolean; signed_in: boolean};
  /** Something to agree to in a browser, before what is under way can go on. */
  page: string | null;
  autostart: boolean; awake: boolean; backup: {on: boolean; folder: string; last: number | null; failed: string | null; list: Backup[]};
  busy: Job | null; failed: {what: Job; why: string} | null;
}
/** `kept` is null on a server that nobody looks after. `live`: steps are being done elsewhere, so it is asked more often. */
export function useKept(live = false) {
  const {data, error, reload} = useLoad<{kept: Kept | null}>('/admin/server'), kept = data?.kept, often = live || Boolean(kept?.busy);
  useEffect(() => {
    if (kept === null) return;
    const timer = setInterval(() => { if (!document.hidden) void reload(); }, often ? 1500 : 15_000);
    return () => clearInterval(timer);
  }, [often, kept === null, reload]);
  useEffect(() => { void refreshSite(); }, [kept?.address]);
  /** True once it is accepted; what takes long goes on afterwards. */
  const change = async (order: object, done?: string) => { const ok = await attempt(api('POST', '/admin/server', order), done); await reload(); return ok; };
  return {kept, error, reload, change};
}

const Step = ({n, done, t, sub, bad, right}: {n: number; done: boolean; t: string; sub?: string; bad?: string; right?: ReactNode}) => (
  <li className="flex min-h-[60px] items-center gap-3 py-2">
    <span className={cn('grid size-6 flex-none place-items-center rounded-full text-[13px] font-medium', done ? 'bg-ink text-paper' : 'bg-fill')}>{done ? <Check className="size-3.5" strokeWidth={3} /> : n}</span>
    <span className="min-w-0 flex-1 text-left"><span className="block text-[15px]">{t}</span>{bad ? <span className="bad block text-[13px]" role="alert">{bad}</span> : sub ? <span className="dim block text-[13px]">{sub}</span> : null}</span>
    {right}
  </li>
);
/** What makes the server reachable from phones: each step can be done once the one before it is. */
export function Reach({kept, change}: {kept: Kept; change: (order: object) => Promise<boolean>}) {
  const {installed, signed_in} = kept.tailscale, why = (job: Job) => (kept.failed?.what === job ? kept.failed.why : undefined), opened = useRef('');
  useEffect(() => { if (kept.page && opened.current !== kept.page) { opened.current = kept.page; window.open(kept.page, '_blank', 'noopener'); } }, [kept.page]);
  const act = (job: Job, name: string, ready: boolean) => (kept.busy === job
    ? kept.page ? <Btn size="sm" nativeButton={false} render={<a href={kept.page} target="_blank" rel="noreferrer" />}>打开网页</Btn> : <StarRing size={24} label="正在进行" />
    : <Btn size="sm" kind={ready ? 'main' : 'plain'} disabled={!ready || Boolean(kept.busy)} onClick={() => void change({what: job})}>{name}</Btn>);
  return (
    <ol className="flex flex-col">
      <Step n={1} done={installed} t={installed ? '这台电脑已安装 Tailscale' : '安装 Tailscale'} right={installed ? null : <Btn size="sm" kind="main" nativeButton={false} render={<a href="https://tailscale.com/download/windows" target="_blank" rel="noreferrer" />}>下载</Btn>} />
      <Step n={2} done={signed_in} t={signed_in ? '已登录 Tailscale' : '登录 Tailscale'} sub={signed_in ? undefined : '个人使用免费'} bad={signed_in ? undefined : why('sign_in')} right={signed_in ? null : act('sign_in', '登录', installed)} />
      <Step n={3} done={Boolean(kept.address)} t="开通网址" sub="电脑名会出现在网址里，网址只有加入的设备能打开" bad={why('open')} right={kept.address ? null : act('open', '开通', signed_in)} />
    </ol>
  );
}
/** For every phone of the family alike. */
export const OnPhone = ({address}: {address: string}) => (
  <div className="flex flex-col gap-4">
    <div className="flex items-center gap-5">
      <span className="flex-none rounded-2xl bg-white p-2 shadow-[0_0_0_1px_var(--line)]"><Qr text={address} size={134} /></span>
      <ol className="flex min-w-0 flex-col"><Step n={1} done={false} t="安装并登录 Tailscale" sub="家人用自己的账户，由你邀请加入" /><Step n={2} done={false} t="扫码打开繁星" /></ol>
    </div>
    <div className="flex items-center gap-2 rounded-2xl bg-fill py-2.5 pr-2.5 pl-4"><span className="code min-w-0 flex-1 text-left">{address}</span><Btn size="sm" icon={Copy} onClick={() => void copy(address)}>复制</Btn></div>
  </div>
);
