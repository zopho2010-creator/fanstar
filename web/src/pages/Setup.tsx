import {useEffect, useState, type FormEvent, type ReactNode} from 'react';
import {Navigate, useLocation} from 'react-router-dom';
import {api, ApiError, setToken} from '@/api';
import {enlarge} from '@/lib/client';
import {StarRing} from '@/ui/Mark';
import {Btn} from '@/ui/parts';
import {useBusy} from '@/ui/popups';
import {OnPhone, Reach, useKept} from './kept';

const Page = ({title, sub, children}: {title: string; sub: string; children: ReactNode}) => (
  <div className="scrolls h-full"><main className="mx-auto flex min-h-full w-full max-w-[420px] flex-col justify-center gap-6 px-5 py-8">
    <header className="text-center"><h1 className="text-[24px] leading-tight font-semibold">{title}</h1><p className="dim mt-1.5 text-[14px]">{sub}</p></header>
    {children}
  </main></div>
);
// A fresh page: it begins signed in, and in a window of the usual size.
const enter = () => { enlarge(); location.replace('/'); };

/** The first steps on a new server. Only whoever got the key with the address can take them. */
export default function Setup() {
  const key = useLocation().hash.slice(1), [open, setOpen] = useState<boolean | null>(null), [made, setMade] = useState(false);
  useEffect(() => { api<{open: boolean}>('GET', '/setup').then(r => setOpen(r.open), () => setOpen(false)); }, []);
  if (made) return <Phones />;
  if (open === null) return null;
  return open && key ? <First code={key} done={() => setMade(true)} /> : <Navigate to="/" replace />;
}

const EMPTY = {display_name: '', username: '', password: '', again: ''};
function First({code, done}: {code: string; done: () => void}) {
  const [form, setForm] = useState(EMPTY), [wrong, setWrong] = useState(''), [busy, run] = useBusy();
  const submit = (event: FormEvent) => {
    event.preventDefault();
    const missing = !form.display_name.trim() ? '请输入昵称' : !form.username.trim() ? '请输入账户名' : form.password.length < 6 ? '密码至少 6 位' : form.password !== form.again ? '两次输入的密码不一致' : '';
    if (missing) { setWrong(missing); return; }
    void run(async () => {
      try { setToken((await api<{token?: string}>('POST', '/setup', {key: code, display_name: form.display_name, username: form.username, password: form.password}))?.token); done(); }
      catch (error) { setWrong(error instanceof ApiError ? error.message : '操作失败，请重试'); }
    });
  };
  const field = (name: keyof typeof form, placeholder: string, more: object = {}) => (
    <input className="field" value={form[name]} onChange={e => { setForm({...form, [name]: e.target.value}); setWrong(''); }} placeholder={placeholder} aria-label={placeholder} {...more} />
  );
  return (
    <Page title="创建管理员" sub="这是你自己的账户，也用来管理服务器">
      <form className="flex flex-col gap-3" onSubmit={submit} noValidate>
        {field('display_name', '昵称', {autoComplete: 'nickname', autoFocus: true})}
        {field('username', '账户名，用于登录和被搜索', {autoComplete: 'username', autoCapitalize: 'none', spellCheck: false})}
        {field('password', '密码，至少 6 位', {type: 'password', autoComplete: 'new-password'})}
        {field('again', '再次输入密码', {type: 'password', autoComplete: 'new-password'})}
        {wrong ? <p className="bad text-center text-[14px]" role="alert">{wrong}</p> : null}
        <Btn type="submit" kind="main" size="lg" wide className="mt-1" disabled={busy}>创建</Btn>
      </form>
    </Page>
  );
}
function Phones() {
  const {kept, error, change} = useKept(true), nobody = kept === null || Boolean(error && !kept);
  useEffect(() => { if (nobody) enter(); }, [nobody]);
  if (!kept) return <div className="grid h-full place-items-center"><StarRing size={64} /></div>;
  if (!kept.address || kept.busy === 'open') return (
    <Page key="reach" title="让手机也能连上" sub="通过 Tailscale，不需要域名">
      <Reach kept={kept} change={change} />
      <Btn size="lg" wide disabled={kept.busy === 'open'} onClick={enter}>只在这台电脑上使用</Btn>
    </Page>
  );
  return <Page key="phone" title="在手机上打开" sub="家里人的手机也这样连"><OnPhone address={kept.address} /><Btn kind="main" size="lg" wide onClick={enter}>完成</Btn></Page>;
}
