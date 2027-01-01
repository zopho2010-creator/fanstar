import {useEffect, useState, type ReactNode} from 'react';
import {useLocation, useNavigate} from 'react-router-dom';
import {X} from 'lucide-react';
import {api, isNativeApp} from '@/api';
import {pushState, type PushState} from '@/device/push';
import {inClient} from '@/lib/client';
import {useStore} from '@/sync/store';
import {Card, Ic, Row, Tick} from '@/ui/parts';
import {attempt} from '@/ui/popups';
import {PHONE, useOffers} from '../clients';
import {firstPath, guideOf, hasBots, isOpen, pastOf, pastPath, stepsOf, type AppFor, type Guide as State, type Step} from './guide';

export const setGuide = (guide: State) => api('PATCH', '/me', {preferences: {guide}});
export const useGuide = () => useStore(s => (s.me ? isOpen(guideOf(s.me.preferences), hasBots(s)) : false));
/** Something from before was brought along, wherever that was done. */
export const notePast = () => {
  const s = useStore.getState();
  if (isOpen(guideOf(s.me?.preferences), hasBots(s))) void api('PATCH', '/me', {preferences: {guide_past: true}}).catch(() => {});
};

/** On the home screen of an iPhone the pages are an app of their own. */
const alone = () => matchMedia('(display-mode: standalone)').matches || Boolean((navigator as {standalone?: boolean}).standalone);
function useApp(): AppFor | undefined {
  const {data, error} = useOffers();
  if (isNativeApp() || inClient || alone()) return 'here';
  if (PHONE === 'iphone') return 'iphone';
  if (!data) return error ? null : undefined;
  if (PHONE === 'android') return data.clients.android ? 'android' : 'home';
  return null;   // on a computer the client comes with adding it
}
/** Asked again on every page: it is switched on in the settings. */
function usePush() {
  const {pathname} = useLocation(), [state, setState] = useState<PushState>('checking');
  useEffect(() => { let on = true; void pushState().then(now => { if (on) setState(now); }, () => { if (on) setState('missing'); }); return () => { on = false; }; }, [pathname]);
  return state;
}

const APPS: Record<Exclude<AppFor, null>, [string, string]> = {
  here: ['安装客户端', ''], android: ['下载安卓 APP', '直接从桌面打开'], iphone: ['添加到主屏幕', '打开更快，还能收到通知'],
  home: ['添加到主屏幕', '直接从桌面打开'],
};
/** What a new user has not done yet, on top of the chats until it is done or put away. */
export function Guide() {
  const go = useNavigate(), s = useStore(), app = useApp(), push = usePush();
  const past = pastOf(s), bots = hasBots(s), known = app !== undefined && push !== 'checking';
  const steps = known ? stepsOf({bots, computers: Object.values(s.machines).some(m => !m.removed), past: past !== null, brought: s.me?.preferences.guide_past === true, push, app}) : [], done = steps.filter(x => x.done).length, over = known && done === steps.length;
  useEffect(() => { if (over) void setGuide('done').catch(() => {}); }, [over]);
  if (!known || over) return null;
  const toPast = () => go(!past ? '/me/machines/new' : past.bot ? pastPath(past.bot) : bots ? `/me/machines/${past.machine}/h/${encodeURIComponent(past.harness)}` : firstPath(s));
  // Every one leads to a page of its own. Waiting here for what the browser asks would keep all of them from being pressed.
  const rows: Record<Step, [ReactNode, string, () => void]> = {
    computer: ['添加电脑', 'Windows 或 Linux', () => go('/me/machines/new')],
    bot: ['新建第一个 Bot', '私聊和群聊都能用', () => go(firstPath(s))],
    past: ['导入以前的会话和记忆', '来自电脑上的 AI 程序', toPast],
    push: ['开启通知', '有新消息时提醒', () => go('/me/notifications')],
    app: [...APPS[app ?? 'here'], () => go('/download')],
  };
  return (
    <section className="guide" aria-label="开始使用">
      <Card inset={44}>
        <header><h2>开始使用</h2><span className="dim">{done} / {steps.length}</span><Ic icon={X} label="关闭" onClick={() => void attempt(setGuide('closed'))} /></header>
        {steps.map(x => { const [t, sub, begin] = rows[x.id]; return <Row s key={x.id} lead={<Tick on={x.done} />} t={x.done ? <span className="dim">{t}</span> : t} label={x.done ? undefined : String(t)} sub={x.done ? undefined : sub} chev={!x.done} onClick={x.done ? undefined : begin} />; })}
      </Card>
    </section>
  );
}
