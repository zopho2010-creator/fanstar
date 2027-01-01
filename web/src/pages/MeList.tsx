import {useLocation, useNavigate} from 'react-router-dom';
import {useIsDesktop} from '@/lib/media';
import {Bell, Blocks, BookMarked, BotMessageSquare, CircleArrowUp, Cloud, Download, MessageSquareWarning, Monitor, Rocket, ShieldCheck, SunMoon} from 'lucide-react';
import {isNativeApp} from '@/api';
import {canUpdate, useUpdate} from '@/device/update';
import {inClient} from '@/lib/client';
import {useLoad} from '@/lib/load';
import {useApis, useMyMachines} from '@/sync/select';
import {useStore} from '@/sync/store';
import {PersonFace} from '@/ui/Face';
import {Row, Sq} from '@/ui/parts';
import {attempt} from '@/ui/popups';
import {guideOf} from './start/guide';
import {setGuide} from './start/Checklist';
import type {OwnAssistant} from './AssistantPage';
import {openUpdate} from './Update';

export const LOOKS = [['system', '跟随系统'], ['light', '白天'], ['dark', '黑夜']] as const;

function Update() {
  const {here, offer} = useUpdate();
  return <Row s chev lead={<Sq icon={CircleArrowUp} />} t={<>版本更新{offer ? <i className="dot" /> : null}</>} label="版本更新" right={offer ? `有新版本 ${offer.version}` : here} onClick={() => void openUpdate()} />;
}
export function MeList() {
  const go = useNavigate(), me = useStore(s => s.me), {pathname} = useLocation(), machines = useMyMachines(), apis = useApis(), desktop = useIsDesktop(), online = machines.filter(m => m.online).length, at = (to: string) => ({to, on: pathname.startsWith(to), s: true, chev: true}) as const;
  const {data: assistant} = useLoad<OwnAssistant>(me ? '/me/assistant' : null);
  if (!me) return null;
  return (
    <>
      <header className="top"><h1 className="big">我</h1></header>
      <div className="list scrolls">
        <Row chev to="/me/profile" on={pathname === '/me/profile'} lead={<PersonFace name={me.name} avatar={me.avatar} />} t={me.name} sub={me.username} />
        {desktop ? null : <Row {...at('/me/machines')} lead={<Sq icon={Monitor} />} t="电脑" right={online ? `${online} 台在线` : machines.length ? '离线' : '暂无'} />}
        <Row {...at('/me/apis')} lead={<Sq icon={Cloud} />} t="模型 API" right={apis.length ? `${apis.length} 个` : '暂无'} />
        <Row {...at('/me/memory')} lead={<Sq icon={BookMarked} />} t="记忆" />
        <Row {...at('/me/abilities')} lead={<Sq icon={Blocks} />} t="能力包" />
        <Row {...at('/me/assistant')} lead={<Sq icon={BotMessageSquare} />} t="留言助手" right={assistant ? assistant.enabled ? '已启用' : '未启用' : ''} />
        <Row {...at('/me/notifications')} lead={<Sq icon={Bell} />} t="通知" />
        <Row {...at('/me/look')} lead={<Sq icon={SunMoon} />} t="外观" right={LOOKS.find(l => l[0] === window.fanLook())?.[1]} />
        <Row {...at('/me/account')} lead={<Sq icon={ShieldCheck} />} t="账户与安全" />
        {inClient || isNativeApp() ? null : <Row {...at('/download')} lead={<Sq icon={Download} />} t="下载客户端" />}
        {guideOf(me.preferences) === 'closed' ? <Row s chev lead={<Sq icon={Rocket} />} t="开始使用" onClick={() => void attempt(setGuide('open')).then(ok => { if (ok) go('/'); })} /> : null}
        <Row {...at('/me/feedback')} lead={<Sq icon={MessageSquareWarning} />} t="意见反馈" />
        {canUpdate() ? <Update /> : null}
      </div>
    </>
  );
}
