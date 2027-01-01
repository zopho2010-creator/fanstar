import {useRef, useState, type CSSProperties, type FormEvent, type ReactNode} from 'react';
import {Link} from 'react-router-dom';
import {api, ApiError, isNativeApp, setToken} from '@/api';
import {inClient, otherServer, useThisComputer} from '@/lib/client';
import {useIsDesktop} from '@/lib/media';
import {BotFace, PersonFace} from '@/ui/Face';
import {Star} from '@/ui/Mark';
import {Btn} from '@/ui/parts';
import {useBusy} from '@/ui/popups';
import {cn} from '@/lib/utils';
import {ScanLogin} from './ScanLogin';

/** Where on the orbit, how large, and who: a name, or the shape and colour of a Bot. */
const ORBIT: Array<[number, number, string | [number, number]]> = [
  [3, 44, '小雨'], [18, 34, [7, 6]], [37, 46, [1, 4]], [53, 40, '老周'], [69, 32, [4, 8]], [84, 38, [2, 1]],
];
/** The way in, from the logo: people and Bots on one orbit, around the star or around whoever invites. */
export function Sky({center, title, sub, wide, children}: {center?: ReactNode; title: string; sub: ReactNode; wide?: boolean; children: ReactNode}) {
  return (
    <div className="scrolls h-full"><div className="entry">
      <div className="flex flex-col items-center">
      <div className="sky" aria-hidden="true">
        <svg viewBox="0 0 320 224" fill="none"><ellipse cx="160" cy="112" rx="140" ry="64" transform="rotate(-28 160 112)" stroke="var(--fill2)" strokeWidth="1.5" /></svg>
        <span className="mid">{center ?? <Star size={112} />}</span>
        {ORBIT.map(([at, size, who]) => <span key={at} className="on" style={{'--at': `${at}%`} as CSSProperties}>{typeof who === 'string' ? <PersonFace name={who} size={size} /> : <BotFace shape={who[0]} color={who[1]} size={size} />}</span>)}
      </div>
      <h1 className="mt-6 text-center text-[28px] leading-tight font-semibold">{title}</h1>
      <p className="dim mt-2 text-center">{sub}</p>
      </div>
      <div className={wide ? 'flex items-center gap-11' : 'w-full max-w-[336px]'}>{children}</div>
    </div></div>
  );
}

export function Login() {
  const [username, setUsername] = useState(''), [password, setPassword] = useState(''), [wrong, setWrong] = useState(''), [busy, run] = useBusy(), wide = useIsDesktop(), computer = useThisComputer();
  const name = useRef<HTMLInputElement>(null), secret = useRef<HTMLInputElement>(null);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!username.trim()) { setWrong('请输入账户名'); name.current?.focus(); return; }
    if (!password) { setWrong('请输入密码'); secret.current?.focus(); return; }
    void run(async () => {
      // A fresh page: nothing of whoever was here before stays in memory.
      try {
        const res = await api<{token?: string}>('POST', '/login', {username: username.trim(), password, device: computer.name || undefined});
        setToken(res?.token);
        location.reload();
      } catch (error) { setWrong(error instanceof ApiError ? error.message : '操作失败，请重试'); }
    });
  };
  return (
    <Sky title="繁星" sub="你我皆繁星" wide={wide}>
      <form className={cn('flex flex-col gap-3', wide && 'w-[280px]')} onSubmit={submit} noValidate>
        <input ref={name} className="field" value={username} onChange={e => { setUsername(e.target.value); setWrong(''); }} placeholder="账户名" aria-label="账户名" autoComplete="username" autoCapitalize="none" spellCheck={false} />
        <input ref={secret} className="field" type="password" value={password} onChange={e => { setPassword(e.target.value); setWrong(''); }} placeholder="密码" aria-label="密码" autoComplete="current-password" aria-invalid={Boolean(wrong && username.trim())} />
        {wrong ? <p className="bad text-center text-[14px]" role="alert">{wrong}</p> : null}
        <Btn type="submit" kind="main" size="lg" wide className="mt-1" disabled={busy}>登录</Btn>
        <Btn size="lg" wide nativeButton={false} render={<Link to="/join" />}>注册</Btn>
        {inClient && computer.name && !computer.paired ? <Btn kind="text" className="self-center" onClick={otherServer}>更换服务器</Btn> : null}
        {inClient || isNativeApp() ? null : <Btn kind="text" className="self-center" nativeButton={false} render={<Link to="/download" />}>下载客户端</Btn>}
      </form>
      {wide ? <div className="scanside"><span className="h-[196px] w-px" style={{background: 'var(--line)'}} /><ScanLogin /></div> : null}
    </Sky>
  );
}
