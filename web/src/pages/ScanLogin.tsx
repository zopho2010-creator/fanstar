import {useCallback, useEffect, useRef, useState} from 'react';
import {RefreshCw} from 'lucide-react';
import {api, ApiError, setToken} from '@/api';
import {inClient, useThisComputer} from '@/lib/client';
import {useSite} from '@/lib/site';
import {Btn} from '@/ui/parts';
import {Qr} from '@/ui/Qr';

interface Asked { code: string; ticket: string; minutes: number }
const EVERY = 2000;
/** What a phone scans to sign in here: this page keeps the ticket and asks until the phone has said yes. */
export function ScanLogin() {
  const name = useThisComputer(s => s.name), [asked, setAsked] = useState<Asked | null>(null), [over, setOver] = useState(''), turn = useRef(0), site = useSite();
  const begin = useCallback(async () => {
    const mine = ++turn.current;
    setOver('');
    try { const got = await api<Asked>('POST', '/login/requests', name ? {device: name} : {}); if (mine === turn.current) setAsked(got); }
    catch (error) { if (mine === turn.current) { setAsked(null); setOver(error instanceof ApiError && error.status === 429 ? error.message : '无法获取二维码'); } }
  }, [name]);
  // The name of the computer comes a moment after the page.
  useEffect(() => { if (!inClient || name) { void begin(); return; } const wait = setTimeout(() => void begin(), 1000); return () => clearTimeout(wait); }, [begin, name]);
  useEffect(() => () => { turn.current++; }, []);
  useEffect(() => {
    if (!asked) return;
    let on = true, busy = false;
    const until = Date.now() + asked.minutes * 60_000;
    const look = async () => {
      if (busy || document.hidden) return;
      if (Date.now() > until) { setOver('二维码已失效'); setAsked(null); return; }
      busy = true;
      try {
        const got = await api<{waiting?: boolean; token?: string}>('POST', '/login/ticket', {ticket: asked.ticket});
        if (on && !got.waiting) { setToken(got.token); location.reload(); return; }
      } catch (error) {
        // Without a network it goes on asking.
        if (on && error instanceof ApiError && error.status >= 400 && error.status < 500) { setOver('二维码已失效'); setAsked(null); }
      }
      busy = false;
    };
    const timer = setInterval(() => void look(), EVERY), back = () => void look();
    document.addEventListener('visibilitychange', back);
    return () => { on = false; clearInterval(timer); document.removeEventListener('visibilitychange', back); };
  }, [asked]);
  return (
    <div className="flex w-[280px] flex-col items-center text-center">
      <div className={asked ? 'qr' : 'qr over'}>{asked ? <Qr text={`${site}/scan/${asked.code}`} size={160} /> : over ? <Btn icon={RefreshCw} onClick={() => void begin()}>刷新</Btn> : null}</div>
      <b className="mt-4 text-[15px] font-medium">{over || '扫码登录'}</b>
      <span className="dim mt-0.5 text-[13px]">用手机相机或繁星的“扫一扫”</span>
    </div>
  );
}
