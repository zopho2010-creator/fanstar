import type {ReactNode} from 'react';
import {api, ApiError, gatewayUrl, useAuthMedia} from '@/api';
import type {MarketCategory, MarketShot} from '@/panel/market';
import {Btn} from '@/ui/parts';
import {notify, useBusy, useClose} from '@/ui/popups';
import {viewPictures} from '@/ui/viewer';

// What the market, an index of another place and the page of one plugin show in the same way.

/** `all`: may also be none of them. `children`: what else narrows the list. */
export const Categories = ({list, value, onChange, all, children}: {list: MarketCategory[]; value: string; onChange: (id: string) => void; all?: boolean; children?: ReactNode}) => (
  <div className="flex flex-wrap items-center gap-1.5">{[...(all ? [{id: '', name: '全部'}] : []), ...list].map(c => <Btn key={c.id} size="sm" kind={value === c.id ? 'main' : undefined} aria-pressed={value === c.id} onClick={() => onChange(c.id)}>{c.name}</Btn>)}{children}</div>
);
/** What a plugin is for, and below it who made it and the like. */
export const About = ({of, meta}: {of: {summary?: string; about?: string}; meta: Array<string | false | null | undefined>}) => {
  const words = of.summary || of.about, small = meta.filter(Boolean).join('，');
  return <span className="flex flex-col gap-0.5">{words ? <span>{words}</span> : null}{small ? <span className="text-[12px] text-ink3">{small}</span> : null}</span>;
};
export const Standing = ({disabled, unlisted}: {disabled: boolean; unlisted: boolean}) => (disabled ? <span className="bad text-[12px] font-normal">已停用</span> : unlisted ? <span className="dim text-[12px] font-normal">已下架</span> : null);
export function More({n, total, busy, more}: {n: number; total: number; busy: boolean; more: () => unknown}) {
  if (n >= total) return null;
  return <div className="flex flex-col items-center gap-2 pt-4"><span className="dim text-[12px]">已显示 {n} / {total}</span><Btn size="sm" disabled={busy} onClick={() => void more()}>{busy ? '加载中…' : '加载更多'}</Btn></div>;
}

export function ShotImage({url, alt, className}: {url: string; alt: string; className: string}) {
  const src = useAuthMedia(gatewayUrl(url));
  return <img src={src ?? undefined} alt={alt} loading="lazy" className={className} />;
}
export const viewShots = (name: string, shots: MarketShot[], at: number) =>
  void viewPictures(shots.map((x, i) => ({src: gatewayUrl(x.url), name: `${name} 截图 ${i + 1}`})), at);

/** Fetches a plugin from elsewhere; the popup it was asked from closes when that worked. */
export function useImport(onDone: (id: string) => void) {
  const close = useClose(), [busy, run] = useBusy();
  const bring = (path: 'url' | 'github', body: object, done = '导入成功') => void run(async () => {
    try {
      const {id} = await api<{id: string}>('POST', `/market/import/${path}`, body);
      notify(done, {tone: 'good'});
      close();
      onDone(id);
    } catch (error) { notify(error instanceof ApiError ? error.message : '导入失败，请重试', {tone: 'danger'}); }
  });
  return [bring, busy] as const;
}
