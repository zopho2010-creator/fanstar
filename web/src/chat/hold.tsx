import {useEffect, useRef, useState, type MouseEvent, type PointerEvent} from 'react';
import {Mic, X} from 'lucide-react';
import {api, ApiError} from '@/api';
import {getDeviceBridge} from '@/device/native';
import {record, whyNot, type Recorder, type Recording} from '@/device/record';
import {cn} from '@/lib/utils';
import type {Quote} from '@/protocol';
import {sendMade} from '@/sync/outbox';
import {notify} from '@/ui/popups';
import {upload} from './attachments';
import {clock, MOST} from './Voice';

// Held down it records, let go it sends, moved up it sends nothing. The message box gives words, the microphone the
// recording itself. A short tap stays a tap.

const HOLD = 350, SHORTEST = 600, AWAY = 24, MOVES = 10;   // ms, ms, px above the box, px until it is no hold any more
type Kind = 'words' | 'voice';
interface Now { kind: Kind; away: boolean; seconds: number; on: boolean }

/** `begun`: the quote goes along now. `kept`: it could not be sent, what was said is still here. */
export function useHold(chat: string, {begun, kept}: {begun: () => Quote | undefined; kept: (recording: Recording, why: string) => void}) {
  const [now, setNow] = useState<Now | null>(null), stop = useRef<((sends: boolean) => void) | null>(null), held = useRef(false), forget = useRef(0), latest = useRef({begun, kept});
  latest.current = {begun, kept};
  useEffect(() => () => stop.current?.(false), [chat]);

  const give = async (kind: Kind, recorder: Recorder) => {
    const quote = latest.current.begun(), recording = await recorder.stop();
    try {
      await sendMade({chat, quote}, kind === 'words' ? '正在转文字' : '正在发送', async () => (kind === 'words'
        ? {text: (await api<{text: string}>('POST', '/speech', recording.file)).text}
        : {files: [await upload(chat, recording.file, recording.seconds)]}));
    } catch (error) {
      const {message, code} = error instanceof ApiError ? error : {message: '操作失败，请重试', code: ''};
      notify(message, {tone: 'danger'});
      if (code !== 'nothing_said') latest.current.kept(recording, kind === 'words' ? '未能转成文字' : '发送失败，请重试');
    }
  };
  const press = (kind: Kind) => (e: PointerEvent<HTMLElement>) => {
    if (e.button || !e.isPrimary || stop.current) return;
    const {pointerId, clientX, clientY} = e, box = e.currentTarget.closest('.comp');
    let recorder: Recorder | null = null, since = 0, begins = false, over = false, away = false, tick = 0;
    const end = (sends: boolean) => {
      if (over) return;
      over = true;
      stop.current = null;
      clearTimeout(timer); clearInterval(tick);
      for (const [name, on] of listens) window.removeEventListener(name, on as EventListener);
      if (!begins) return;
      forget.current = window.setTimeout(() => { held.current = false; }, 400);   // the click that follows is none
      setNow(null);
      const long = recorder ? Date.now() - since : 0;
      if (sends && recorder && long >= SHORTEST) { void give(kind, recorder); return; }
      recorder?.cancel();
      if (sends) notify('说话时间太短，请按住再说');
    };
    const begin = () => {
      clearTimeout(forget.current);
      begins = held.current = true;
      void getDeviceBridge().haptics('light');
      setNow({kind, away, seconds: 0, on: false});
      record().then(r => {
        if (over) { r.cancel(); return; }
        recorder = r; since = Date.now();
        setNow({kind, away, seconds: 0, on: true});
        tick = window.setInterval(() => {
          const seconds = Math.floor((Date.now() - since) / 1000);
          if (seconds >= MOST - 1) end(true); else setNow({kind, away, seconds, on: true});
        }, 250);
      }, (error: DOMException) => { if (!over) { end(false); notify(whyNot(error), {tone: 'danger'}); } });
    };
    const move = (m: globalThis.PointerEvent) => {
      if (m.pointerId !== pointerId) return;
      if (!begins) { if (Math.hypot(m.clientX - clientX, m.clientY - clientY) > MOVES) end(false); return; }
      const next = m.clientY < (box?.getBoundingClientRect().top ?? 0) - AWAY;
      if (next !== away) { away = next; setNow(n => n && {...n, away}); }
    };
    const listens: Array<[string, (e: globalThis.PointerEvent) => void]> = [
      ['pointermove', move], ['pointerup', u => { if (u.pointerId === pointerId) end(!away); }], ['pointercancel', c => { if (c.pointerId === pointerId) end(false); }],
    ];
    for (const [name, on] of listens) window.addEventListener(name, on as EventListener);
    const timer = window.setTimeout(begin, HOLD);
    stop.current = end;
  };
  const hold = (kind: Kind) => ({onPointerDown: press(kind), onContextMenu: (e: MouseEvent) => { if (stop.current) e.preventDefault(); }});
  /** Was it held just now? Then the click that comes with letting go means nothing. */
  return {now, hold, wasHeld: () => held.current};
}

/** Lies over the message box, which stays below it: a phone follows the finger only as long as what it touched is there. */
export function HoldBar({now: {kind, away, seconds, on}}: {now: Now}) {
  return (
    <div className="l1 absolute inset-0 z-10 items-center! rounded-[24px] bg-raised p-2 select-none" role="status">
      {away ? null : <i className="rec ml-3" />}
      <span className={cn('min-w-0 flex-1 truncate', away ? 'bad pl-3' : 'pl-1.5')}>{away ? '松开取消' : on ? `${clock(seconds)}　松开发${kind === 'words' ? '文字' : '语音'}，上滑取消` : '正在打开麦克风'}</span>
      <span key={String(away)} className={cn('btn ic', away ? 'no' : 'send')}>{away ? <X className="i" /> : <Mic className="i" />}</span>
    </div>
  );
}
