import {useCallback, useEffect, useState} from 'react';
import {Navigate, Route, Routes} from 'react-router-dom';
import {Download, Image as ImageIcon, Laptop, Smartphone, Trash2} from 'lucide-react';
import {api, ApiError, apiUrl, clearToken} from '@/api';
import {pickFiles, squarePicture} from '@/device';
import {pushOff, pushOn, usePushState} from '@/device/push';
import {download} from '@/ui/save';
import {useLoad} from '@/lib/load';
import {fileSize, moment} from '@/lib/time';
import {cn} from '@/lib/utils';
import {useStore} from '@/sync/store';
import {editText} from '@/ui/edit';
import {BotFace, PersonFace} from '@/ui/Face';
import {Loading, StarRing} from '@/ui/Mark';
import {Pending} from '@/ui/Pending';
import {Btn, Card, FaceEdit, Gap, Hero, Label, Page, Row, Seg, Sq, Toggle} from '@/ui/parts';
import {ask, attempt, Menu, notify, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {AssistantPage} from './AssistantPage';
import {LOOKS} from './MeList';
import {Feedback, WriteFeedback} from './Feedback';

const dateTime = (at: number) => {
  const d = new Date(at), same = d.getFullYear() === new Date().getFullYear();
  return d.toLocaleString('zh-CN', {...(same ? {} : {year: 'numeric'}), month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit', hour12: false});
};

export default function MePages() {
  return (
    <Routes>
      <Route path="profile" element={<Profile />} /><Route path="assistant" element={<AssistantPage />} /><Route path="notifications" element={<Notifications />} /><Route path="look" element={<Look />} /><Route path="account" element={<Account />} /><Route path="account/logins" element={<Logins />} /><Route path="account/export" element={<Export />} /><Route path="feedback" element={<Feedback />} /><Route path="feedback/new" element={<WriteFeedback />} />
      <Route path="" element={null} /><Route path="*" element={<Navigate to="/me" replace />} />
    </Routes>
  );
}

function Profile() {
  const me = useStore(s => s.me)!, [busy, run] = useBusy();
  const picture = () => void run(async () => {
    const [file] = await pickFiles({accept: 'image/*', many: false});
    if (!file) return;
    let small: Blob;
    try { small = await squarePicture(file); } catch { notify('图片无法打开，请更换图片', {tone: 'danger'}); return; }
    await attempt(api('PUT', '/me/avatar', small));
  });
  const face = <PersonFace name={me.name} avatar={me.avatar} size={88} />;
  return (
    <Page up="/me">
      <Hero face={me.avatar ? <Menu trigger={<FaceEdit disabled={busy}>{face}</FaceEdit>} items={() => [
        {icon: ImageIcon, label: '更换头像', on: picture}, {icon: Trash2, label: '移除头像', danger: true, on: () => void run(() => attempt(api('DELETE', '/me/avatar')))},
      ]} /> : <FaceEdit disabled={busy} onClick={picture}>{face}</FaceEdit>}
        title={me.name} onTitle={() => editText({title: '昵称', value: me.name, max: 30, save: display_name => api('PATCH', '/me', {display_name})})} sub={me.username} />
      <Label>好友可见</Label>
      <Card>
        <Row s chev t="个人简介" right={me.about || '未填写'} onClick={() => editText({title: '个人简介', value: me.about ?? '', max: 200, lines: 4, empty: true, save: about => api('PATCH', '/me', {about})})} />
      </Card>
      <Label>仅 Bot 可见</Label>
      <Card>
        <Row s chev t="称呼" right={me.call_name || '未填写'} onClick={() => editText({title: '称呼', value: me.call_name ?? '', max: 30, empty: true, save: call_name => api('PATCH', '/me', {call_name})})} />
        <Row s chev t="个人偏好" right={me.wishes || '未填写'} onClick={() => editText({title: '个人偏好', value: me.wishes ?? '', max: 1000, lines: 6, empty: true, hint: '例如：回复先说结论', note: '仅 Bot 可见，不用于群聊。', save: wishes => api('PATCH', '/me', {wishes})})} />
      </Card>
    </Page>
  );
}
/** What one needs to get in, and the way out. */
function Account() {
  const me = useStore(s => s.me)!, {data} = useLoad<{items: unknown[]}>('/me/logins');
  const out = async () => {
    if (await ask({title: '退出登录？', yes: '退出', danger: false})) {
      if (await attempt(api('POST', '/logout'))) { clearToken(); location.assign('/'); }
    }
  };
  return (
    <Page title="账户与安全" up="/me">
      <Card>
        <Row s t="账户名" right={me.username} />
        <Row s chev t="修改密码" onClick={() => openPopup(<Password />)} />
        <Row s chev t="登录设备" right={data ? `${data.items.length} 台` : ''} to="/me/account/logins" />
      </Card>
      <Gap />
      <Card><Row s chev t="数据导出" to="/me/account/export" /></Card>
      <Gap />
      <Card><Row s danger t="退出登录" onClick={() => void out()} /></Card>
      <Gap />
      <Card><Row s danger t="注销账户" onClick={() => openPopup(<CloseAccount />)} /></Card>
    </Page>
  );
}
function Password() {
  const [old, setOld] = useState(''), [next, setNext] = useState(''), close = useClose(), [busy, run] = useBusy(), ready = old && next.length >= 6;
  const save = () => { if (ready) void run(async () => { if (await attempt(api('POST', '/me/password', {old, new: next}), '密码已修改，其他设备需重新登录')) close(); }); };
  return (
    <Popup title="修改密码" action={<Btn kind="main" disabled={!ready || busy} onClick={save}>保存</Btn>}>
      <form className="flex flex-col gap-2.5 pb-2" onSubmit={e => { e.preventDefault(); save(); }}>
        <input className="field" type="password" autoComplete="current-password" placeholder="当前密码" aria-label="当前密码" value={old} onChange={e => setOld(e.target.value)} autoFocus />
        <input className="field" type="password" autoComplete="new-password" placeholder="新密码，至少 6 位" aria-label="新密码" maxLength={200} value={next} onChange={e => setNext(e.target.value)} /><button type="submit" hidden />
      </form>
    </Popup>
  );
}
function CloseAccount() {
  const [password, setPassword] = useState(''), [wrong, setWrong] = useState(''), [busy, run] = useBusy();
  const submit = () => {
    if (!password) return;
    void run(async () => {
      try { await api('POST', '/me/close', {password}); clearToken(); location.assign('/'); }
      catch (err) { setWrong(err instanceof ApiError ? err.message : '操作失败，请重试'); }
    });
  };
  return (
    <Popup title="注销账户" action={<Btn kind="danger" disabled={!password || busy} onClick={submit}>注销</Btn>}>
      <form className="flex flex-col gap-3 pb-2" onSubmit={e => { e.preventDefault(); submit(); }}>
        <p className="dim px-1 text-[14px] leading-relaxed">注销后无法恢复。你的电脑将断开并移除，群聊中的 Bot 将撤回，你将退出所有群聊；好友关系、未使用的邀请、仅你或已注销用户可见的私聊和导出文件将被清除。与他人共有的聊天会保留，并显示为“已注销用户”。</p>
        {wrong ? <p className="bad px-1 text-[14px]" role="alert">{wrong}</p> : null}
        <input className="field" type="password" autoComplete="current-password" placeholder="输入当前密码以确认" aria-label="当前密码" aria-invalid={Boolean(wrong)} value={password} onChange={e => { setPassword(e.target.value); setWrong(''); }} autoFocus />
        <button type="submit" hidden />
      </form>
    </Popup>
  );
}

const KINDS: Array<[string, Array<[string, string]>]> = [['通知内容', [['message', '好友的消息'], ['mention', '群聊中 @ 我'], ['group', '群聊其他消息'], ['social', '好友申请和分享'], ['remind', '插件提醒']]], ['Bot', [['ask', '待我确认'], ['done', '任务完成'], ['failed', '任务出错']]]];
const CHANNELS: Array<[string, string]> = [['web', '网页'], ['apple', '苹果'], ['huawei', '华为'], ['xiaomi', '小米']];
function Notifications() {
  const [state, setState] = usePushState(), [busy, run] = useBusy(), wants = useStore(s => s.me?.preferences ?? {});
  const push = useLoad<{key: string; kinds?: Record<string, boolean>}>('/push');
  const turn = (on: boolean) => run(() => attempt((on ? pushOn() : pushOff()).then(setState)));
  const words = {on: '', off: '', refused: '已被浏览器禁止，请在浏览器的网站设置中允许', missing: '该浏览器不支持；iPhone 需先将网页添加到主屏幕', checking: ''}[state];
  return (
    <Page title="通知" up="/me">
      <Card><Row s wrap t="本设备通知" sub={busy && state === 'off' ? '等待浏览器授权，请在提示中选择“允许”' : words} right={<Toggle on={state === 'on'} disabled={busy || state === 'refused' || state === 'missing' || state === 'checking'} label="本设备通知" onChange={turn} />} /></Card>
      {KINDS.map(([title, list]) => (
        <div key={title}><Label>{title}</Label><Card>{list.map(([kind, name]) => <Row s key={kind} t={name} right={<Toggle on={wants[`push_${kind}`] !== false} label={name} onChange={on => attempt(api('PATCH', '/me', {preferences: {[`push_${kind}`]: on ? null : false}}))} />} />)}</Card></div>
      ))}
      <Label>推送通道</Label>
      <Card>
        {push.error ? <Row s wrap t="暂时无法读取推送通道" sub={push.error.message} />
          : !push.data ? <Row s t="正在读取…" />
          : CHANNELS.map(([key, name]) => {
            const on = Boolean(push.data?.kinds?.[key]);
            return <Row s key={key} t={name} right={on ? <span className="good">已开启</span> : <span className="dim">未配置</span>} />;
          })}
      </Card>
    </Page>
  );
}

/** Both looks side by side, so their colours stand here as they are in colors.css. */
const SAMPLE = {light: ['#fff', '#ececee', '#17171a'], dark: ['#101012', '#313135', '#e9e9ec'], system: ['linear-gradient(105deg,#fff 50%,#101012 50%)', '#9c9ca4', '#6d6d76']};
const SIZES = [['small', '小'], ['usual', '标准'], ['large', '大'], ['larger', '特大']] as const;
function Look() {
  const [now, setNow] = useState(() => window.fanLook()), [size, setSize] = useState(() => window.fanSize());
  return (
    <Page title="外观" up="/me">
      <div className="grid grid-cols-3 gap-4 p-2.5">
        {LOOKS.map(([key, name]) => { const [back, bubble, own] = SAMPLE[key], on = key === now; return (
          <button type="button" key={key} aria-pressed={on} className={cn('text-center text-[14px]', on && 'tint')} onClick={() => { window.fanLook(key); setNow(key); }}>
            <span className="mb-2 flex h-40 flex-col justify-center gap-2 rounded-2xl p-3" style={{background: back, boxShadow: on ? '0 0 0 2px var(--tint)' : '0 0 0 1px var(--line)'}}>
              {[['60%', bubble], ['45%', bubble], ['55%', own], ['70%', bubble]].map(([width, background], k) => <i key={k} className="h-3 rounded-full" style={{width, background, alignSelf: k === 2 ? 'flex-end' : undefined}} />)}
            </span>{name}
          </button>
        ); })}
      </div>
      <Label>字号</Label>
      <Seg value={size} list={SIZES} onChange={next => setSize(window.fanSize(next))} />
      <div className="mt-3.5 rounded-[18px] px-3.5 pb-4 shadow-[0_0_0_1px_var(--line)]" aria-hidden>
        <div className="m me"><div className="mb"><div className="bub l">周六几点出发？</div></div></div>
        <div className="m"><BotFace shape={1} color={4} size={32} still /><div className="mb"><div className="bub l">九点半，避开早高峰</div></div></div>
      </div>
    </Page>
  );
}

interface LoginRow { id: string; client: string; device: string; created_at: number; last_seen_at: number; expires_at: number; current: boolean }
const CLIENT_NAME: Record<string, string> = {web: '网页', ios: 'iOS', android: 'Android'};
const clientLabel = (client: string) => CLIENT_NAME[client] ?? client;
function Logins() {
  const {data, error, reload} = useLoad<{items: LoginRow[]}>('/me/logins'), list = data?.items ?? [], here = list.find(l => l.current), others = list.filter(l => !l.current);
  const dropOne = (l: LoginRow) => attempt(api('DELETE', `/me/logins/${l.id}`), '已退出').then(reload);
  const dropOthers = () => attempt(api('DELETE', '/me/logins'), '已退出其他设备').then(reload);
  const rename = (l: LoginRow) => editText({title: '设备名称', value: l.device, max: 30, save: device => api('PATCH', `/me/logins/${l.id}`, {device}).then(reload)});
  const icon = (l: LoginRow) => <Sq icon={l.client === 'ios' || l.client === 'android' || /iPhone|Android|手机/.test(l.device) ? Smartphone : Laptop} />;
  return (
    <Page title="登录设备" up="/me/account">
      <Pending of={{data, error, reload}} />
      {here ? <><Label>本机</Label><Card inset={54}><Row s wrap lead={icon(here)} t={here.device || clientLabel(here.client)} sub={`${clientLabel(here.client)}，当前在线，${dateTime(here.expires_at)} 过期`} right={<Btn size="sm" onClick={() => rename(here)}>重命名</Btn>} /></Card></> : null}
      {others.length ? (
        <><Label>其他</Label><Card inset={54}>{others.map(l => <Row s wrap key={l.id} lead={icon(l)} t={l.device || clientLabel(l.client)} sub={`${clientLabel(l.client)}，${moment(l.last_seen_at)} 使用过，${dateTime(l.expires_at)} 过期`} right={<><Btn size="sm" onClick={() => rename(l)}>重命名</Btn><Btn size="sm" onClick={() => void dropOne(l)}>退出</Btn></>} />)}</Card>
          <Gap /><Card><Row s danger t="退出其他全部设备" onClick={() => void ask({title: '退出其他全部设备？', yes: '退出'}).then(yes => { if (yes) void dropOthers(); })} /></Card></>
      ) : null}
    </Page>
  );
}

type ExportState =
  | {state: 'none'}
  | {state: 'waiting' | 'ready' | 'failed'; size: number | null; created_at: number; expires_at: number};
function Export() {
  const [info, setInfo] = useState<ExportState | null>(null), [error, setError] = useState(''), [busy, run] = useBusy();
  const load = useCallback(async (quiet = false) => {
    try { const next = await api<ExportState>('GET', '/me/export'); setInfo(next); setError(''); }
    catch (err) { if (!quiet) setError(err instanceof ApiError ? err.message : '读取导出状态失败'); }
  }, []);
  useEffect(() => { void load(); }, [load]);
  useEffect(() => {
    if (info?.state !== 'waiting') return;
    const timer = window.setInterval(() => { void load(true); }, 3000);
    return () => window.clearInterval(timer);
  }, [info?.state, load]);
  const start = () => void run(async () => {
    try {
      const next = await api<ExportState>('POST', '/me/export');
      setInfo(next);
      setError('');
      notify(next.state === 'waiting' ? '正在打包数据，请稍候' : '导出状态已更新', {tone: 'good'});
    } catch (err) {
      const message = err instanceof ApiError ? err.message : '操作失败，请重试';
      setError(message);
      notify(message, {tone: 'danger'});
    }
  });
  return (
    <Page title="数据导出" up="/me/account">
      {error ? <p className="words bad mb-3" role="alert">{error}</p> : null}
      {!info ? (!error ? <Loading text="正在读取导出状态…" /> : null)
        : info.state === 'none' ? (
          <>
            <Card><Row s wrap t="暂无导出记录" sub="打包成 ZIP，3 天内有效" /></Card>
            <Btn kind="main" size="lg" wide className="mt-4" disabled={busy} onClick={start}>导出我的数据</Btn>
          </>
        ) : info.state === 'waiting' ? (
          <Card><Row s wrap t="正在打包你的数据" sub={`开始于 ${moment(info.created_at)}`} right={<StarRing size={20} label="打包中" />} /></Card>
        ) : info.state === 'ready' ? (
          <>
            <Card>
              <Row s wrap t="数据已准备好" sub={`打包于 ${moment(info.created_at)}`} right={<span className="good">已就绪</span>} />
              <Row s t="文件大小" right={info.size != null ? fileSize(info.size) : '未知'} />
              <Row s t="过期时间" right={dateTime(info.expires_at)} />
            </Card>
            <Btn kind="main" size="lg" wide className="mt-4" onClick={() => void download(apiUrl('/me/export/file'), '我的繁星数据.zip')}><Download className="i" />下载 ZIP</Btn>
            <Btn wide className="mt-2.5" disabled={busy} onClick={start}>重新导出</Btn>
          </>
        ) : (
          <>
            <Card><Row s wrap t="上次导出失败" sub="请重试；如多次失败，请联系管理员" right={<span className="bad">失败</span>} /></Card>
            <Btn kind="main" size="lg" wide className="mt-4" disabled={busy} onClick={start}>重新导出</Btn>
          </>
        )}
    </Page>
  );
}
