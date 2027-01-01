import {useState} from 'react';
import {Copy, ExternalLink} from 'lucide-react';
import {api, ApiError} from '@/api';
import {copy} from '@/lib/clipboard';
import {Btn, Label} from '@/ui/parts';
import {attempt, notify, openPopup, Popup, progress, useBusy, useClose} from '@/ui/popups';

// What one does with the programs of a computer from more than one page.

interface LoginResult { login: string; account?: string; link?: string | null; code?: string | null; paste?: boolean }

export const safeHref = (url: string | null | undefined) => {
  if (!url) return null;
  try { const parsed = new URL(url); return parsed.protocol === 'https:' || parsed.protocol === 'http:' ? parsed.href : null; } catch { return null; }
};

/** Looks again for programs, and at whether they are signed in. */
export async function scanPrograms(machine: string) {
  const notice = progress('正在重新检查电脑上的程序…');
  try { await attempt(api('POST', `/machines/${machine}/ask`, {op: 'harness.scan', args: {}}), '检查完成'); }
  finally { notice.close(); }
}
export async function signIn(machine: string, harness: string, account?: string) {
  try {
    const started = await api<LoginResult>('POST', `/machines/${machine}/ask`, {op: 'account.login', args: {harness, ...(account ? {account} : {})}});
    openPopup(<LoginPopup machineId={machine} data={started} />);
  } catch (error) {
    notify(error instanceof ApiError ? error.message : '操作失败，请重试', {tone: 'danger'});
  }
}
function LoginPopup({machineId, data}: {machineId: string; data: LoginResult}) {
  const close = useClose(), [value, setValue] = useState(''), [busy, run] = useBusy();
  const link = safeHref(data.link), canSubmit = Boolean(data.paste && value.trim());
  const submit = () => void run(async () => {
    if (await attempt(api('POST', `/machines/${machineId}/logins/${encodeURIComponent(data.login)}/code`, {code: value.trim()}), '已提交，等待登录完成')) close();
  });
  const cancel = () => void run(async () => {
    await attempt(api('POST', `/machines/${machineId}/ask`, {op: 'account.cancel', args: {login: data.login}}), '已取消登录');
    close();
  });
  return (
    <Popup title="账户登录" cancel="关闭" action={data.paste ? <Btn kind="main" disabled={!canSubmit || busy} onClick={submit}>提交</Btn> : undefined}>
      <div className="flex flex-col gap-3 pb-3">
        {data.code ? (
          <div className="box">
            <div className="dim small text-center">请在验证页面输入这组代码</div>
            <div className="bigcode py-1!">{data.code}</div>
            <Btn icon={Copy} onClick={() => void copy(data.code!)}>复制代码</Btn>
          </div>
        ) : null}
        {link ? (
          <div className="box">
            <div className="code break-all">{link}</div>
            <div className="pairbtn">
              <Btn icon={Copy} onClick={() => void copy(link)}>复制链接</Btn>
              <a className="btn main" href={link} target="_blank" rel="noopener noreferrer"><ExternalLink className="i" />打开页面</a>
            </div>
          </div>
        ) : null}
        {data.paste ? (
          <div>
            <Label>回传码或回调地址</Label>
            <textarea className="field" rows={3} value={value} onChange={e => setValue(e.target.value)} maxLength={4096} placeholder="完成验证后，将页面显示的验证码或地址粘贴到此处" aria-label="回传码" autoFocus />
          </div>
        ) : null}
        <Btn kind="no" wide disabled={busy} onClick={cancel}>取消登录</Btn>
      </div>
    </Popup>
  );
}
