import {useEffect, useRef, useState} from 'react';
import {ArrowUp, Pause, Play, X} from 'lucide-react';
import {fetchCredentials, fileUrl, headers, read} from '@/api';
import {record, whyNot, type Recorder, type Recording} from '@/device/record';
import type {FilePart} from '@/protocol';
import {Ic} from '@/ui/parts';
import {attempt, notify, useBusy} from '@/ui/popups';
import {upload} from './attachments';

export const MOST = 300;   // seconds, as the gateway has it
export const clock = (seconds: number) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;

/** The gateway lets pages play `data:` for this alone. */
const SILENT = 'data:audio/wav;base64,UklGRigAAABXQVZFZm10IBIAAAABAAEARKwAAIhYAQACABAAAABkYXRhAgAAAAEA';
let playing: HTMLAudioElement | null = null;   // one at a time
/** Read whole before it plays: phones ask for pieces otherwise, and the type it is stored with is the one it is played as. */
export function Voice({file}: {file: FilePart}) {
  const audio = useRef<HTMLAudioElement | null>(null), mounted = useRef(true), [on, setOn] = useState(false), [busy, run] = useBusy();
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      const player = audio.current;
      if (!player) return;
      player.pause();
      if (playing === player) playing = null;
      if (player.src.startsWith('blob:')) URL.revokeObjectURL(player.src);
    };
  }, []);
  const toggle = () => {
    if (on) { audio.current?.pause(); return; }
    // Unlock HTMLAudioElement with a silent play() inside the user gesture so iOS Safari allows playback after async fetch.
    let player = audio.current;
    const fresh = !player;
    if (!player) {
      player = audio.current = new Audio(SILENT);
      void player.play().then(() => { if (player && player.src === SILENT) player.pause(); }, () => {});
    }
    void run(async () => {
      await attempt((async () => {
        if (fresh) {
          try {
            const answer = await fetch(fileUrl(file.id), {credentials: fetchCredentials(), headers: headers()});
            if (!answer.ok) await read(answer);
            const url = URL.createObjectURL(new Blob([await answer.arrayBuffer()], {type: file.mime}));
            if (!mounted.current) { URL.revokeObjectURL(url); return; }
            player.src = url;
            player.onplay = () => setOn(true);
            player.onpause = player.onended = () => setOn(false);
          } catch (err) {
            audio.current = null;
            throw err;
          }
        }
        if (!mounted.current) return;
        if (playing !== player) playing?.pause();
        playing = player;
        await player.play();
      })());
    });
  };
  return (
    <button type="button" className="bub" disabled={busy} aria-label={`${on ? '停止' : '播放'}语音 ${file.seconds} 秒`} onClick={toggle}>
      <span className="flex items-center gap-2" style={{minWidth: 60 + Math.min(120, (file.seconds ?? 0) * 4)}}>{on ? <Pause className="i" /> : <Play className="i" />}{clock(file.seconds ?? 0)}</span>
      {file.text ? <span className="block text-[14px] opacity-80">{file.text}</span> : null}
    </button>
  );
}

/** One that could not be sent, and why. */
export interface Kept { recording: Recording; why: string }
/** Takes the place of the message box while it records. `given`: it was recorded before and only has to be sent. */
export function RecordBar({chat, given, done}: {chat: string; given?: Kept; done: (file: FilePart | null) => void}) {
  const recorder = useRef<Recorder | null>(null), timerRef = useRef(0), mounted = useRef(true), kept = useRef<Recording | null>(given?.recording ?? null);
  const [seconds, setSeconds] = useState(0), [state, setState] = useState<'opening' | 'on' | 'failed'>(given ? 'failed' : 'opening'), [busy, run] = useBusy();
  const send = useRef(() => {});
  useEffect(() => {
    mounted.current = true;
    if (kept.current) return;
    let gone = false;
    record().then(r => {
      if (gone) { r.cancel(); return; }
      recorder.current = r;
      setState('on');
      timerRef.current = window.setInterval(() => setSeconds(s => s + 1), 1000);
    }, (error: DOMException) => { if (!gone) { notify(whyNot(error), {tone: 'danger'}); done(null); } });
    return () => { gone = true; mounted.current = false; clearInterval(timerRef.current); recorder.current?.cancel(); recorder.current = null; };
  }, []);   // begins once, with this bar
  send.current = () => void run(async () => {
    clearInterval(timerRef.current);
    let recorded = kept.current;
    if (!recorded) {
      const r = recorder.current;
      if (!r) return;
      recorder.current = null;
      recorded = kept.current = await r.stop();
    }
    let part: FilePart | null = null;
    await attempt(upload(chat, recorded.file, recorded.seconds).then(p => { part = p; }));
    if (!mounted.current) return;
    if (part) { kept.current = null; done(part); } else setState('failed');
  });
  useEffect(() => { if (seconds >= MOST - 1) send.current(); }, [seconds]);
  return (
    <div className="l1 items-center!">
      <Ic icon={X} label="取消录音" disabled={busy} onClick={() => done(null)} />{state === 'failed' ? null : <i className="rec" />}<span className="flex-1 pl-1.5">{busy ? '正在发送' : state === 'opening' ? '正在打开麦克风' : state === 'failed' ? given?.why ?? '发送失败，请重试' : `正在录音 ${clock(seconds)}`}</span>
      <Ic icon={ArrowUp} label="发送语音" kind="plain" className="send" disabled={busy || state === 'opening'} onClick={() => send.current()} />
    </div>
  );
}
