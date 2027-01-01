import {ChevronLeft, Laptop, Monitor, Smartphone, Terminal, type LucideIcon} from 'lucide-react';
import type {ReactNode} from 'react';
import {useNavigate, useSearchParams} from 'react-router-dom';
import {fileSize} from '@/lib/time';
import {Star} from '@/ui/Mark';
import {Btn, Card, Ic, Label, Row, Sq} from '@/ui/parts';
import {Qr} from '@/ui/Qr';
import {Command, InstallButton, NO_MAC, PageAddress, PHONE, SMART_SCREEN, SYSTEMS, useDownloads, useOffers, type Offer, type Offers, type System} from './clients';

type Kind = System | 'android' | 'iphone';
const WITH_CODE = '在繁星的“添加电脑”里输入终端显示的配对码';
const KINDS: Record<Kind, {name: string; icon: LucideIcon; steps: string[]}> = {
  windows: {name: 'Windows', icon: Monitor, steps: ['打开下载的文件，按提示安装', SMART_SCREEN, '登录后，点“添加”连接这台电脑']},
  mac: {name: 'Mac', icon: Laptop, steps: []},
  linux: {name: 'Linux', icon: Terminal, steps: ['在终端运行命令', WITH_CODE]},
  android: {name: '安卓', icon: Smartphone, steps: ['点下载，等待完成', '打开安装包，允许浏览器安装应用', '安装后登录']},
  iphone: {name: 'iPhone', icon: Smartphone, steps: ['用 Safari 打开这个网址', '点分享按钮，在底部或“…”里', '选“添加到主屏幕”']},
};
/** What is done first when this is open on another device than the one it is for. */
const THERE: Partial<Record<Kind, string>> = {windows: '在电脑上打开这个网址，点下载', linux: '在电脑上打开这个网址，复制命令'};
/** Without an app of its own a phone puts the pages on its home screen. */
const HOME = ['用浏览器打开这个网址', '点浏览器的菜单', '选“添加到主屏幕”'];
const isPhone = (kind: Kind) => kind === 'android' || kind === 'iphone';
const wayTo = (kind: Kind, offers: Offers) => {
  const offer = kind === 'iphone' || kind === 'mac' ? null : offers[kind], home = kind === 'iphone' || (kind === 'android' && !offer);
  return {offer, home, steps: kind === 'android' && home ? HOME : KINDS[kind].steps};
};
/** WeChat opens links by itself and lets nobody download a program there. */
const IN_WECHAT = /MicroMessenger/i.test(navigator.userAgent) && PHONE !== null;

const Steps = ({list}: {list: string[]}) => <ol className="howto">{list.map(t => <li key={t}><span>{t}</span></li>)}</ol>;
const Missing = ({kind}: {kind: Kind}) => <p className="dim text-[14px]">{kind === 'mac' ? NO_MAC : `服务器暂未提供 ${KINDS[kind].name} 版`}</p>;
const Name = ({children}: {children: ReactNode}) => <h2 className="mb-3 text-center text-[17px] font-semibold">{children}</h2>;
const about = (o: Offer) => `${o.version}，${fileSize(o.size)}`;

/** Where the clients are to be had. Open to everybody, so that the address can be passed on. */
export default function Download() {
  const {data, error, reload} = useOffers(), offers = data?.clients, go = useNavigate(), [query] = useSearchParams(), asked = query.get('for') ?? '', kind = asked in KINDS ? asked as Kind : null;
  return (
    <div className="scrolls h-full"><main className="getpage">
      <Ic icon={ChevronLeft} label="返回" className="self-start" onClick={() => (window.history.state?.idx ? go(-1) : go('/'))} />
      <div className="flex flex-col items-center"><Star size={76} /><h1 className="mt-3 text-[28px] leading-tight font-semibold">下载繁星</h1></div>
      {IN_WECHAT ? <div className="mt-7"><Name>请在浏览器中打开</Name><Steps list={['点右上角的“…”', '选“在浏览器打开”']} /></div>
        : error ? <div className="mt-7 flex flex-col items-center gap-3"><p className="words bad">{error.message}</p><Btn onClick={() => void reload()}>重试</Btn></div>
        : !offers ? null
        : PHONE ? <OnPhone own={PHONE} kind={kind ?? PHONE} offers={offers} />
        : kind && isPhone(kind) ? <ForPhone kind={kind} offers={offers} />
        : (
          <>
            <div className="getcards">
              {SYSTEMS.map(([kind, name]) => {
                const Icon = KINDS[kind].icon, {offer, steps} = wayTo(kind, offers);
                return (
                  <section key={kind} aria-label={name}>
                    <Icon className="size-[30px]" strokeWidth={1.75} /><h2>{name}</h2>
                    <div className="mid">{!offer ? <Missing kind={kind} /> : kind === 'windows' ? <><InstallButton kind="windows" /><span className="dim text-[13px]">{about(offer)}</span></> : <Command system="linux" />}</div>
                    {offer ? <Steps list={steps} /> : null}
                  </section>
                );
              })}
            </div>
            <div className="mt-5"><Others not={k => !isPhone(k)} /></div>
          </>
        )}
    </main></div>
  );
}
const Others = ({not, own}: {not: (kind: Kind) => boolean; own?: Kind}) =>
  <Card inset={54}>{(Object.keys(KINDS) as Kind[]).filter(k => !not(k)).map(k => <Row key={k} s chev lead={<Sq icon={KINDS[k].icon} />} t={KINDS[k].name} to={k === own ? '/download' : `/download?for=${k}`} />)}</Card>;

/** A phone looked up on a computer takes the address from the screen. */
function ForPhone({kind, offers}: {kind: Kind; offers: Offers}) {
  const downloads = useDownloads(), {home, steps} = wayTo(kind, offers);
  return (
    <div className="mt-7">
      <Name>{KINDS[kind].name}</Name>
      <div className="mb-4 flex justify-center"><span className="rounded-2xl bg-white p-3"><Qr text={downloads} size={150} /></span></div>
      <Steps list={[kind === 'iphone' ? '扫码，用 Safari 打开' : home ? '扫码，用浏览器打开' : '用手机扫码，在浏览器中下载', ...steps.slice(1)]} />
    </div>
  );
}

/** What this phone can use comes first; the rest is one tap away. */
function OnPhone({own, kind, offers}: {own: Kind; kind: Kind; offers: Offers}) {
  const here = kind === own, {offer, home, steps} = wayTo(kind, offers), there = home || offer, first = THERE[kind] ?? '在安卓手机上打开这个网址，点下载';
  return (
    <div className="mt-7">
      {here && kind === 'android' && offer ? <div className="mb-4 flex flex-col items-center gap-2.5"><InstallButton kind="android" wide /><span className="dim text-[13px]">{about(offer)}</span></div>
        : <Name>{here && home ? '添加到主屏幕' : KINDS[kind].name}</Name>}
      {there ? null : <div className="text-center"><Missing kind={kind} /></div>}
      {!here && there ? <div className="mb-3"><PageAddress /></div> : null}
      {there ? <Steps list={here || home ? steps : [first, ...steps.slice(isPhone(kind) ? 1 : 0)]} /> : null}
      <Label>其他设备</Label>
      <Others not={k => k === kind} own={own} />
    </div>
  );
}
