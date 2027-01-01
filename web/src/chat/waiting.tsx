import {useEffect, useState} from 'react';
import type {Motion} from '@/protocol';
import {useStore} from '@/sync/store';

// What an administrator chose for the time until a Bot says something: a line, and how the face beside it moves.

export const MOTIONS: Array<[Motion, string]> = [['look', '张望'], ['hop', '跳动'], ['sway', '摇摆'], ['breathe', '呼吸'], ['roll', '翻滚'], ['any', '随机']];
const MOVES = MOTIONS.map(m => m[0]).filter(m => m !== 'any');
/** By chance is one for the whole answer, the same on every device. */
export const useMotion = (began: number) => useStore(s => (s.motion === 'any' ? MOVES[Math.floor(began / 1000) % MOVES.length] : s.motion));

export function useNow(live: boolean) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => { if (!live) return; const timer = setInterval(() => setNow(Date.now()), 1000); return () => clearInterval(timer); }, [live]);
  return now;
}
/** Another one every 8 seconds. */
export function WaitingLine({began}: {began: number}) {
  const now = useNow(true), told = useStore(s => s.lines), lines = told.length ? told : ['正在思考'];
  return lines[Math.floor(began / 1000 + Math.max(0, now - began) / 8000) % lines.length];
}
