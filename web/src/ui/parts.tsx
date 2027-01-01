import {useEffect, useRef, useState, type ComponentProps, type MouseEvent, type ReactNode} from 'react';
import {Link, useLocation, useNavigate} from 'react-router-dom';
import {Button} from '@base-ui/react/button';
import {Switch} from '@base-ui/react/switch';
import {Toggle as Choice} from '@base-ui/react/toggle';
import {ToggleGroup} from '@base-ui/react/toggle-group';
import {Check, ChevronDown, ChevronLeft, ChevronRight, Pencil, Plus, Search as SearchIcon, X, type LucideIcon} from 'lucide-react';
import {cn} from '@/lib/utils';

// The controls and rows every page is made of. Their look is in styles/app.css.

type Kind = 'plain' | 'main' | 'soft' | 'no' | 'danger' | 'text' | 'bare';
export function Btn({kind = 'plain', size = '', wide, icon: Icon, className, children, ...props}: ComponentProps<typeof Button> & {
  kind?: Kind; size?: '' | 'sm' | 'lg'; wide?: boolean; icon?: LucideIcon;
}) {
  return <Button className={cn('btn', kind, size, wide && 'wide', className as string)} {...props}>{Icon ? <Icon className="i" /> : null}{children}</Button>;
}
export function Ic({icon: Icon, label, kind = 'bare', className, ...props}: ComponentProps<typeof Button> & {icon: LucideIcon; label: string; kind?: Kind}) {
  return <Button className={cn('btn ic', kind, className as string)} aria-label={label} title={label} {...props}><Icon className="i" /></Button>;
}
export const Sq = ({icon: Icon}: {icon: LucideIcon}) => <span className="sq"><Icon className="i" /></span>;
export const Tick = ({on}: {on: boolean}) => <span className={cn('ck', on && 'y')}>{on ? <Check className="i" /> : null}</span>;
/** It moves at once. When `onChange` gives back a promise it stays there until that is saved, and moves back when it gives false. */
export function Toggle({on, onChange, label, disabled}: {on: boolean; onChange: (on: boolean) => unknown; label: string; disabled?: boolean}) {
  const [wanted, setWanted] = useState<boolean | null>(null), saving = useRef<Promise<unknown> | null>(null), last = useRef(0);
  const change = (next: boolean) => {
    // Several taps are saved in their order, so that the last one is what stays.
    const work = saving.current ? saving.current.then(() => onChange(next)) : onChange(next);
    if (!(work instanceof Promise)) return;   // nothing to wait for
    const n = ++last.current, over = () => { if (n === last.current) setWanted(null); };
    setWanted(next);
    saving.current = work.catch(() => false).then(ok => {
      if (n === last.current) saving.current = null;
      // The news of it may come a moment after the answer.
      if (ok === false) over(); else setTimeout(over, 1500);
    });
  };
  useEffect(() => { if (wanted === on) setWanted(null); }, [wanted, on]);
  return <Switch.Root className="tg tap" checked={wanted ?? on} onCheckedChange={change} aria-label={label} disabled={disabled}><Switch.Thumb render={<i />} /></Switch.Root>;
}
export const Badge = ({n}: {n: number}) => (n > 0 ? <span className="badge">{n > 99 ? '99+' : n}</span> : null);
export const Chosen = () => <Check className="i tint" />;

export interface RowProps {
  lead?: ReactNode; t: ReactNode; sub?: ReactNode;
  /** What stands at the right; `chev` adds the arrow of a row that opens something. */
  right?: ReactNode; chev?: boolean; column?: boolean;
  to?: string; onClick?: (e: MouseEvent) => void; label?: string;
  s?: boolean; on?: boolean; wrap?: boolean; danger?: boolean; className?: string;
}
/** The one row of every list. A click anywhere on it does its action; buttons at its right keep their own. */
export function Row({lead, t, sub, right, chev, column, to, onClick, label, s, on, wrap, danger, className}: RowProps) {
  const name = label ?? (typeof t === 'string' ? t : undefined);
  return (
    <div className={cn('row', s && 's', on && 'on', wrap && 'wrap', className)}>
      {to ? <Link className="cover" to={to} onClick={onClick} aria-label={name} /> : onClick ? <button type="button" className="cover" onClick={onClick} aria-label={name} /> : null}
      {lead}
      <span className="rm"><span className={cn('t', danger && 'bad')}>{t}</span>{sub ? <span className="sub">{sub}</span> : null}</span>
      {right || chev ? <span className={cn('right', column && 'c')}>{typeof right === 'string' ? <span className="cut">{right}</span> : right}{chev ? <ChevronRight className="i chev" /> : null}</span> : null}
    </div>
  );
}
/** `inset`: where the lines between its rows begin, behind the pictures at the left. */
export const Card = ({children, inset = 10}: {children: ReactNode; inset?: number}) => <div className="card" style={{'--in': `${inset}px`} as object}>{children}</div>;
export const Label = ({children}: {children: ReactNode}) => <div className="label">{children}</div>;
export const Gap = () => <div className="h-4" />;
/** One of a few, side by side. */
export function Seg<T extends string | number>({value, list, onChange, className}: {value: T | null; list: ReadonlyArray<readonly [T, string]>; onChange: (value: T) => void; className?: string}) {
  return (
    <ToggleGroup className={cn('seg', className)} value={value === null ? [] : [String(value)]} onValueChange={([next]) => { const one = list.find(x => String(x[0]) === next); if (one) onChange(one[0]); }}>
      {list.map(([id, name]) => <Choice key={id} value={String(id)}>{name}</Choice>)}
    </ToggleGroup>
  );
}
/** Something chosen, like a picture, that can be taken away again. */
export const Removable = ({label, onRemove, disabled, className, children}: {label: string; onRemove?: () => void; disabled?: boolean; className?: string; children: ReactNode}) => (
  <span className={cn('relative', className)}>{children}{onRemove ? <button type="button" className="tap absolute -top-1.5 -right-1.5 grid size-5 place-items-center rounded-full bg-ink text-paper" aria-label={label} disabled={disabled} onClick={onRemove}><X className="size-3" /></button> : null}</span>
);
/** A picture that was picked; pressed, it is shown large. */
export const Thumb = ({src, name, onClick}: {src?: string; name: string; onClick: () => void}) => <button type="button" className="block" aria-label={`查看图片 ${name}`.trim()} onClick={onClick}><img src={src} alt={name} className="size-19 rounded-xl object-cover" /></button>;
export const AddPicture = ({onClick, disabled}: {onClick: () => void; disabled?: boolean}) => <button type="button" className="grid size-19 place-items-center rounded-xl bg-fill" aria-label="添加图片" disabled={disabled} onClick={onClick}><Plus className="i" /></button>;
/** The head of a group in a list; with `onToggle` the group folds. */
export function Sec({children, n, open = true, onToggle}: {children: ReactNode; n?: number; open?: boolean; onToggle?: () => void}) {
  const Arrow = open ? ChevronDown : ChevronRight;
  return onToggle
    ? <button type="button" className="sec" onClick={onToggle} aria-expanded={open}>{children}<b>{n}</b><Arrow className="i" /></button>
    : <div className="sec">{children}<b>{n}</b></div>;
}
export function Search({value, onChange, placeholder = '搜索', autoFocus}: {value: string; onChange: (value: string) => void; placeholder?: string; autoFocus?: boolean}) {
  return <label className="search"><SearchIcon className="i" /><input type="search" value={value} onChange={e => onChange(e.target.value)} placeholder={placeholder} aria-label={placeholder} autoFocus={autoFocus} />{value ? <button type="button" className="tap" aria-label="清空" onClick={() => onChange('')}><X className="i" /></button> : null}</label>;
}
export const Empty = ({children}: {children: ReactNode}) => <p className="dim py-10 text-center text-[14px]">{children}</p>;

/** Back to where one came from; a page opened directly from a link goes to the one above it. */
export function useBack(up: string) {
  const go = useNavigate(), {key} = useLocation();
  return () => { if (key === 'default') go(up, {replace: true}); else go(-1); };
}
export function BackButton({up, onBack}: {up: string; onBack?: () => void}) {
  const back = useBack(up);
  return <Ic icon={ChevronLeft} label="返回" onClick={onBack ?? back} />;
}
/** A page of rows: its name above, changed where it stands with `onTitle`, back at the left, at most one or two actions at the right. Without `up` there is nothing to go back to; `onBack` where back is not where one came from. */
export function Page({title = '', onTitle, up, onBack, right, children}: {title?: ReactNode; onTitle?: () => void; up?: string; onBack?: () => void; right?: ReactNode; children: ReactNode}) {
  return (
    <>
      <header className={cn('back', up ?? 'pl-5!')}>{up ? <BackButton up={up} onBack={onBack} /> : null}<span className="t">{onTitle ? <Editable label="修改名称" onClick={onTitle}><span className="cut">{title}</span></Editable> : title}</span>{right}</header>
      <div className="page scrolls"><div>{children}</div></div>
    </>
  );
}
/** Around a face that can be changed; also the trigger of a menu. */
export const FaceEdit = ({children, ...props}: ComponentProps<'button'>) => <button type="button" className="fedit" aria-label="更换头像" title="更换头像" {...props}>{children}<span className="pen"><Pencil className="i" /></span></button>;
/** Words that can be changed where they stand. */
export const Editable = ({label, onClick, children}: {label: string; onClick: () => void; children: ReactNode}) => <button type="button" className="edit" aria-label={label} title={label} onClick={onClick}>{children}<Pencil className="i" /></button>;
/** `onTitle`: the name is changed where it stands; `titleLabel` says so when it is not the name itself. */
export function Hero({face, title, onTitle, titleLabel = '修改名称', sub, children}: {face?: ReactNode; title: string; onTitle?: () => void; titleLabel?: string; sub?: ReactNode; children?: ReactNode}) {
  return <div className="hero">{face}<h1>{onTitle ? <Editable label={titleLabel} onClick={onTitle}>{title}</Editable> : title}</h1>{sub ? <span className="dim">{sub}</span> : null}{children ? <div className="mt-3.5 flex flex-wrap justify-center gap-2.5">{children}</div> : null}</div>;
}
