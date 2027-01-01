import {useEffect, useRef, useState} from 'react';
import {Navigate, useNavigate, useParams} from 'react-router-dom';
import {Monitor, X} from 'lucide-react';
import {frameLoop, QRCanvas, rearCamera} from 'qr/dom.js';
import {api} from '@/api';
import {useLoad} from '@/lib/load';
import {Pending} from '@/ui/Pending';
import {Btn, Empty, Hero, Ic, Page, useBack} from '@/ui/parts';
import {attempt, useBusy} from '@/ui/popups';

/** Where a code leads: signing in elsewhere, an invitation, a computer without a window. Nothing else is opened, and always here:
 *  a server may have several addresses, and one it does not know by this code says so on the page. */
export function placeOf(text: string): string | null {
  let url: URL;
  try { url = new URL(text.trim()); } catch { return null; }
  if (!/^https?:$/.test(url.protocol)) return null;
  return /^\/(scan|join)\/[\w-]+$/.test(url.pathname) ? url.pathname : url.pathname === '/me/machines/new' ? url.pathname + url.search : null;
}
/** The camera, until it sees a code. */
export function Scan() {
  const video = useRef<HTMLVideoElement>(null), go = useNavigate(), back = useBack('/'), [wrong, setWrong] = useState(''), [turn, setTurn] = useState(0);
  useEffect(() => {
    let on = true, end = () => {};
    setWrong('');
    void rearCamera(video.current!).then(camera => {
      if (!on) { camera.stop(); return; }
      const canvas = new QRCanvas();
      let busy = false;
      const stop = frameLoop(() => {
        if (busy) return;
        busy = true;
        // As the camera sees it: what is drawn on the page is cut and scaled.
        void camera.readFrame(canvas, true).then(text => {
          busy = false;
          if (!on || typeof text !== 'string') return;
          const place = placeOf(text);
          if (place) { on = false; navigator.vibrate?.(30); go(place, {replace: true}); } else setWrong('这不是繁星的二维码');
        }, () => { busy = false; });
      }, video.current!);
      end = () => { stop(); camera.stop(); };
    }, (error: Error) => { if (on) setWrong(error.name === 'NotAllowedError' ? '未获得相机权限，请在系统设置中允许后重试' : '无法打开相机'); });
    return () => { on = false; end(); };
  }, [go, turn]);
  return (
    <div className="scanner">
      <video ref={video} muted playsInline autoPlay />
      <header><Ic icon={X} label="关闭" onClick={back} /><b>扫一扫</b><p role="status">{wrong || '将二维码放入框内'}</p>{wrong.includes('相机') ? <Btn onClick={() => setTurn(turn + 1)}>重试</Btn> : null}</header>
      <span className="aim" aria-hidden="true" />
    </div>
  );
}

/** Another device wants to sign in as whoever holds this phone. */
export function AllowLogin() {
  const {code = ''} = useParams(), go = useNavigate(), {data, error, loading} = useLoad<{device: string; ip: string}>(`/login/requests/${encodeURIComponent(code)}`), [busy, run] = useBusy(), [done, setDone] = useState(false);
  const allow = () => void run(async () => { if (await attempt(api('POST', `/login/requests/${encodeURIComponent(code)}`, {}))) setDone(true); });
  if (!code) return <Navigate to="/" replace />;
  const face = <span className="sq size-20! rounded-3xl! [&_.i]:size-10!"><Monitor className="i" /></span>;
  return (
    <Page title="扫码登录" up="/">
      {done ? <><Hero face={face} title={`已在 ${data?.device ?? '该设备'} 上登录`} /><Btn kind="main" size="lg" wide onClick={() => go('/', {replace: true})}>完成</Btn></>
        : loading ? <Pending of={{}} /> : !data ? <Empty>{error?.message ?? '二维码已失效，请刷新后重新扫描'}</Empty> : (
          <>
            <Hero face={face} title={`在 ${data.device} 上登录？`} sub={data.ip} />
            <p className="words text-center">对方将登录你的账户。不是你本人操作，请点“取消”。</p>
            <div className="pairbtn mt-6"><Btn onClick={() => go('/', {replace: true})}>取消</Btn><Btn kind="main" disabled={busy} onClick={allow}>登录</Btn></div>
          </>
        )}
    </Page>
  );
}
