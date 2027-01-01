import {Copy, Download as Get} from 'lucide-react';
import {SITE} from '@/api';
import {copy} from '@/lib/clipboard';
import {useLoad} from '@/lib/load';
import {useSite} from '@/lib/site';
import {Btn} from '@/ui/parts';

// The apps this server gives away. The page for downloads and the adding of a computer offer them in the same way.

export interface Offer { version: string; size: number }
export type Offers = Record<'windows' | 'linux' | 'android', Offer | null>;
export const useOffers = () => useLoad<{clients: Offers}>('/version');
export const useDownloads = () => `${useSite()}/download`;
export const InstallButton = ({kind, wide}: {kind: 'windows' | 'android'; wide?: boolean}) =>
  <Btn kind="main" size="lg" wide={wide} icon={Get} nativeButton={false} render={<a href={`${SITE}/install/${kind}`} download />}>{kind === 'windows' ? '下载 Windows 版' : '下载安卓版'}</Btn>;
/** The phone the pages are open on. An iPad calls itself a Mac, but no Mac can be touched. */
export const PHONE: 'android' | 'iphone' | null = /Android/.test(navigator.userAgent) ? 'android'
  : /iPhone|iPad|iPod/.test(navigator.userAgent) || (/Macintosh/.test(navigator.userAgent) && navigator.maxTouchPoints > 1) ? 'iphone' : null;
export type System = 'windows' | 'mac' | 'linux';
export const SYSTEMS: ReadonlyArray<readonly [System, string]> = [['windows', 'Windows'], ['mac', 'Mac'], ['linux', 'Linux']];
/** That of the computer the pages are open on. */
export const SYSTEM: System | null = PHONE ? null : /Windows NT/.test(navigator.userAgent) ? 'windows' : /Macintosh/.test(navigator.userAgent) ? 'mac' : /Linux/.test(navigator.userAgent) ? 'linux' : null;
export const NO_MAC = '暂不支持连接 Mac，可以用浏览器聊天';
export const SMART_SCREEN = '出现蓝色提示时，点“更多信息”，再点“仍要运行”';
/** Installs the program without its window. It then shows a code. */
export function Command({system}: {system: 'windows' | 'linux'}) {
  const site = useSite(), command = system === 'windows' ? `irm ${site}/install | iex` : `curl -fsSL ${site}/install.sh | sh`;
  return <div className="box"><div className="code">{command}</div><Btn icon={Copy} onClick={() => void copy(command)}>复制命令</Btn></div>;
}
/** For a device that is not the one this is open on. */
export function PageAddress() {
  const at = useDownloads();
  return <div className="box"><div className="code">{at}</div><Btn icon={Copy} onClick={() => void copy(at)}>复制网址</Btn></div>;
}
