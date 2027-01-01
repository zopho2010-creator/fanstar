import {memo, useId, useState, type CSSProperties, type ReactNode} from 'react';
import {avatarUrl, useAuthMedia} from '@/api';
import type {Motion} from '@/protocol';
import {crewOf, findBot, nameOf, otherOf, stateOf, type Mark, type Mood} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';

// Bots are a shape and a colour, their eyes say how they are; people are round.

type Point = (angle: number) => [number, number];
const path = (point: Point) => {
  let d = '';
  for (let k = 0; k < 180; k++) { const [x, y] = point(k / 90 * Math.PI); d += (k ? 'L' : 'M') + (32 + 31 * x).toFixed(1) + ' ' + (32 + 31 * y).toFixed(1); }
  return d + 'Z';
};
const polar = (radius: (angle: number) => number) => path(a => [radius(a) * Math.cos(a), radius(a) * Math.sin(a)]);
const ellipse = (n: number, sx: number, sy: number, turn = 0) => path(a => {
  const c = Math.cos(a), s = Math.sin(a), x = Math.sign(c) * Math.abs(c) ** (2 / n) * sx, y = Math.sign(s) * Math.abs(s) ** (2 / n) * sy;
  return [x * Math.cos(turn) - y * Math.sin(turn), x * Math.sin(turn) + y * Math.cos(turn)];
});
const up = Math.PI / 2;
/** Stored by their place in these lists: only ever add at the end. */
export const SHAPES = [
  ellipse(4.6, .95, .95), polar(a => .9 + .1 * Math.cos(4 * (a - up / 2))), polar(a => .92 + .075 * Math.cos(6 * a)), polar(a => .95 + .04 * Math.cos(10 * a)),
  ellipse(2.5, 1, .84, -.35), polar(a => .88 + .1 * Math.cos(3 * (a + up)) + .015 * Math.cos(6 * (a + up))), polar(a => .9 + .09 * Math.cos(5 * (a + up))), ellipse(3.1, .92, .92, up / 2),
];
export const COLORS = ['#ff7d61', '#ffb244', '#e5c944', '#92cf66', '#48cba6', '#46bcdb', '#739fff', '#ae92f7', '#f487b7', '#abb2be'];
export const randomFace = () => ({shape: Math.floor(Math.random() * SHAPES.length), color: Math.floor(Math.random() * COLORS.length)});
const LOOKS: Record<'idle' | 'work' | 'wait', [number, number]> = {idle: [25, 32], work: [29, 29], wait: [25, 29]};
const LINES = {done: 'M20 34q5-7 10 0M34 34q5-7 10 0', off: 'M20.5 33h9M34.5 33h9'};

export const BotFace = memo(function BotFace({shape, color, mood = 'idle', mark, size = 44, still, move, style}: {shape: number; color: number; mood?: Mood; mark?: Mark; size?: number; still?: boolean; move?: Motion; style?: CSSProperties}) {
  const cut = useId(), sign = mood === 'wait' ? 'wait' : mark === 'done' || mark === 'bad' ? mark : undefined;
  return (
    <svg className="bot" data-mood={still ? undefined : mood} data-move={move} viewBox="0 0 64 64" width={size} height={size} aria-hidden="true" style={mood === 'off' ? {opacity: .5, filter: 'saturate(.25)', ...style} : style}>
      {/* Waiting for me gets a dot everywhere, it has to be found in a long list; how a work ended is marked in the list of chats only. */}
      {sign ? <mask id={cut}><rect width="64" height="64" fill="#fff" /><circle cx="53" cy="53" r="14" fill="#000" /></mask> : null}
      <g mask={sign ? `url(#${cut})` : undefined}>
        <path d={SHAPES[shape % SHAPES.length]} fill={COLORS[color % COLORS.length]} />
        <g className="eyes" fill="#17181b">
          {mood === 'done' || mood === 'off' ? <path d={LINES[mood]} fill="none" stroke="#17181b" strokeWidth="3.6" strokeLinecap="round" />
            : [0, 14].map(x => <ellipse key={x} cx={LOOKS[mood][0] + x} cy={LOOKS[mood][1]} rx="3.7" ry="5" />)}
        </g>
      </g>
      {sign ? <circle cx="53" cy="53" r="10" style={{fill: `var(--${sign === 'wait' ? 'warn-dot' : sign === 'done' ? 'good-dot' : 'alert'})`}} /> : null}
      {sign && sign !== 'wait' ? <path d={sign === 'done' ? 'M48.4 53.3l3.2 3.2 6-6.4' : 'M49.4 49.4l7.2 7.2M56.6 49.4l-7.2 7.2'} fill="none" stroke="#fff" strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" /> : null}
    </svg>
  );
});

export const hueOf = (text: string) => [...text].reduce((n, c) => (n * 31 + c.charCodeAt(0)) % 360, 7);
/** 林小雨 is known by 雨, Anna by A. */
export const letterOf = (name: string) => { const all = [...name.trim()], last = all.at(-1) ?? ''; return (/[\x20-\x7e]/.test(last) ? all[0] : last)?.toLocaleUpperCase(); };
/** The picture they chose, else a character of their name. */
export function PersonFace({name, avatar, size = 44}: {name: string; avatar?: string | null; size?: number}) {
  const [failed, setFailed] = useState<string | null>(null), url = useAuthMedia(avatarUrl(avatar));
  return (
    <span className="person" aria-hidden="true" style={{width: size, height: size, fontSize: size * .4, '--h': hueOf(name)} as CSSProperties}>
      {url && failed !== url ? <img src={url} alt="" onError={() => setFailed(url)} /> : letterOf(name)}
    </span>
  );
}

/** Anybody by id, as they are in this chat. */
export function Face({id, chat, size = 44, still, mark}: {id: string; chat?: Chat; size?: number; still?: boolean; mark?: Mark}) {
  const bot = useStore(s => findBot(s, id, chat)), person = useStore(s => s.people[id]);
  const mood = useStore(s => (bot && !still ? stateOf(s, bot, chat).mood : 'idle')), name = useStore(s => nameOf(s, id, chat));
  return bot ? <BotFace shape={bot.shape} color={bot.color} mood={mark === 'done' ? 'done' : mood} mark={mark} size={size} /> : <PersonFace name={name} avatar={person?.avatar} size={size} />;
}
/** Where up to four faces go, and how large they are, as parts of the whole. */
const SPOTS: [number, [number, number][]][] = [[1, [[0, 0]]], [.64, [[0, 0], [1, 1]]], [.5, [[.5, 0], [0, 1], [1, 1]]], [.48, [[0, 0], [1, 0], [0, 1], [1, 1]]]];
/** The other side of a private chat; a group is its first four members, oneself among them, so that all see the same picture. */
export function ChatFace({chat, size = 44, mark}: {chat: Chat; size?: number; mark?: Mark}) {
  const me = useStore(s => s.me?.id);
  if (chat.kind === 'direct') return <Face id={otherOf(chat, me)} chat={chat} size={size} mark={mark} />;
  const shown = crewOf(chat).slice(0, 4), [part, spots] = SPOTS[Math.max(0, shown.length - 1)], one = size * part;
  return <span className="crowd" style={{width: size, height: size}}>{shown.map((m, n) => <span key={m.id} style={{left: spots[n][0] * (size - one), top: spots[n][1] * (size - one)}}><Face id={m.id} chat={chat} size={one} /></span>)}</span>;
}
/** The face in the list of chats: something new at its top, how things stand at its foot, and a ring around it while a Bot works. */
export function ListFace({chat, mark, children}: {chat: Chat; mark?: Mark; children?: ReactNode}) {
  return <span className="listface">{mark === 'work' ? <i className="turning" role="img" aria-label="工作中" /> : null}<ChatFace chat={chat} mark={mark} />{children}</span>;
}
