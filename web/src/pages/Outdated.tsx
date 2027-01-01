import {useEffect, useState} from 'react';
import {api, isNativeApp} from '@/api';
import {getDeviceBridge} from '@/device';
import {canUpdate} from '@/device/update';
import {Notice} from '@/ui/Guard';
import {Btn} from '@/ui/parts';
import {openUpdate} from './Update';

/** The server no longer understands this version. A page can be loaded anew; an app has to be replaced. */
export function Outdated() {
  const app = isNativeApp(), self = canUpdate(), [link, setLink] = useState<string | null>(null);
  useEffect(() => {
    if (app && !self) void api<{download: Record<string, string | null>}>('GET', '/version').then(v => setLink(v.download[getDeviceBridge().platform] || null)).catch(() => {});
  }, [app, self]);
  if (!app) return <Notice title="繁星已更新" text="请重新加载页面，未发送的文字会保留"><Btn kind="main" onClick={() => location.reload()}>重新加载</Btn></Notice>;
  return (
    <Notice title="请更新繁星" text={self || link ? '当前版本已停止支持，更新后可继续使用' : '当前版本已停止支持，请向管理员获取新版本'}>
      {self ? <Btn kind="main" onClick={() => void openUpdate()}>更新</Btn> : link ? <Btn kind="main" onClick={() => void getDeviceBridge().openExternal(link)}>下载新版本</Btn> : null}
    </Notice>
  );
}
