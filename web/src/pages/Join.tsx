import {useEffect, useState, type FormEvent} from 'react';
import {Link, useParams} from 'react-router-dom';
import {api, ApiError, setToken} from '@/api';
import {codeOf} from '@/lib/invite';
import {PersonFace} from '@/ui/Face';
import {Btn} from '@/ui/parts';
import {useBusy} from '@/ui/popups';
import {Sky} from './Login';

const FIELDS = {display_name: '', username: '', password: ''};
/** Registering: opened from an invitation, or from the login page with a code typed or pasted here. */
export default function Join() {
  const {code: given = ''} = useParams(), [from, setFrom] = useState<string | null>(null), [gone, setGone] = useState(''), [wrong, setWrong] = useState('');
  const [invite, setInvite] = useState(''), [form, setForm] = useState(FIELDS), [busy, run] = useBusy(), code = given || codeOf(invite);
  useEffect(() => {
    setFrom(null); setGone('');
    if (given) api<{name: string}>('GET', `/join/${encodeURIComponent(given)}`).then(r => setFrom(r.name), e => setGone(e.message));
  }, [given]);
  const submit = (event: FormEvent) => {
    event.preventDefault();
    const missing = !code ? '请输入邀请码或邀请链接' : !form.display_name.trim() ? '请输入昵称' : !form.username.trim() ? '请输入账户名' : form.password.length < 6 ? '密码至少 6 位' : '';
    if (missing) { setWrong(missing); return; }
    void run(async () => {
      try {
        const res = await api<{token?: string}>('POST', `/join/${encodeURIComponent(code)}`, form);
        setToken(res?.token);
        location.assign('/');
      } catch (error) { setWrong(error instanceof ApiError ? error.message : '操作失败，请重试'); }
    });
  };
  const field = (name: keyof typeof form, placeholder: string, more: object = {}) => (
    <input className="field" value={form[name]} onChange={e => { setForm({...form, [name]: e.target.value}); setWrong(''); }} placeholder={placeholder} aria-label={placeholder} {...more} />
  );
  if (given && from === null && !gone) return null;
  return (
    <Sky center={from ? <PersonFace name={from} size={88} /> : undefined} title={gone || (from ? `${from}邀请你来繁星` : '注册繁星')}
      sub={gone ? '请联系对方重新发送邀请链接' : from ? '注册后你们就是好友，可以直接聊天' : '邀请码可向已注册的朋友获取'}>
      {gone ? null : (
        <form className="flex flex-col gap-3" onSubmit={submit} noValidate>
          {given ? null : <input className="field" value={invite} onChange={e => { setInvite(e.target.value); setWrong(''); }} placeholder="邀请码或邀请链接" aria-label="邀请码或邀请链接" autoComplete="off" autoCapitalize="none" spellCheck={false} />}
          {field('display_name', '昵称', {autoComplete: 'nickname'})}
          {field('username', '账户名，用于登录和被搜索', {autoComplete: 'username', autoCapitalize: 'none', spellCheck: false})}
          {field('password', '密码，至少 6 位', {type: 'password', autoComplete: 'new-password'})}
          {wrong ? <p className="bad text-center text-[14px]" role="alert">{wrong}</p> : null}
          <Btn type="submit" kind="main" size="lg" wide className="mt-1" disabled={busy}>注册</Btn>
        </form>
      )}
      <Btn size="lg" wide className="mt-3" nativeButton={false} render={<Link to="/" replace />}>{gone ? '去登录' : '已有账户，去登录'}</Btn>
    </Sky>
  );
}
