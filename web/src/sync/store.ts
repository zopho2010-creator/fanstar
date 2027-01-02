import {create} from 'zustand';
import type {Ability, Api, Bot, BotProfile, Change, ChatNews, Contact, Draft as Made, Due, FilePart, FriendRequest, Group, Machine, MachineShare, Me, Member, Message, Motion, News, Offer, Older, Pack, Person, Placement, Pref, Proposal, Quote, Round, Run, RunPart, SharedMachine, Slot, UserNews, Uses, Work} from '@/protocol';

/** One chat as this page holds it: an unbroken run of messages up to the newest, and the work that belongs to them. */
export interface Chat {
  id: string; rev: number; kind: 'direct' | 'group'; title: string | null; owner_id: string | null; last_seq: number;
  /** A topic: the chat with the Bot it belongs to, which has the plugins of all of them. */
  parent_id: string | null;
  /** A talk with the Bot of a friend, in no list, until then. */
  guest_until: number | null;
  members: Record<string, Member>; bots: Record<string, BotProfile>; messages: Message[]; begins: boolean;
  group: Group | null; rounds: Record<string, Round>; slots: Record<string, Slot>;
  runs: Record<string, Run>; parts: Record<string, RunPart[]>; dues: Record<string, Due>;
  placements: Record<string, Placement>; changes: Record<string, Change>; drafts: Record<string, Made>;
  uses: Record<string, Uses>; proposals: Record<string, Proposal>; offers: Record<string, Offer>;
}
/** Written here, not yet seen coming back from the gateway. */
export interface Outgoing {
  client_id: string; chat: string; at: number; text: string; mentions: string[]; quote?: Quote; now?: boolean;
  files: FilePart[];
  /** An attempt was lost; it is tried again. */
  held?: boolean;
  /** What it says or carries is still being made; this is what is done meanwhile. */
  doing?: string;
}
/** A file picked for a message. It is sent up at once, so that sending the message takes no time; `done` when it is there. */
export interface Attached { key: string; name: string; size: number; at: number; done?: FilePart }
export interface Draft { text: string; quote?: Quote; files?: Attached[] }

interface State {
  ready: boolean; online: boolean; signedOut: boolean;
  /** The server no longer understands this version. */
  outdated: boolean;
  userRev: number; me: Me | null;
  people: Record<string, Person>; contacts: Record<string, Contact>; requests: Record<string, FriendRequest>;
  machines: Record<string, Machine>; bots: Record<string, Bot>; memory: UserNews['memory'];
  /** Whom my computers are shared with, and the computers friends share with me. */
  given: Record<string, MachineShare>; shared: Record<string, SharedMachine>;
  abilities: Record<string, Ability>; packs: Record<string, Pack>; apis: Record<string, Api>;
  prefs: Record<string, Pref>; chats: Record<string, Chat>;
  outbox: Outgoing[]; drafts: Record<string, Draft>;
  /** What a Bot at work shows until it says something, for everybody the same. */
  lines: string[]; motion: Motion;
  /** Voice messages can be written down. */
  speech: boolean;
}

export const useStore = create<State>(() => ({
  ready: false, online: false, signedOut: false, outdated: false, userRev: 0, me: null, people: {}, contacts: {}, requests: {}, machines: {}, bots: {}, given: {}, shared: {}, memory: null, abilities: {}, packs: {}, apis: {},
  prefs: {}, chats: {}, outbox: [], drafts: {}, lines: [], motion: 'hop', speech: false,
}));
const {setState: set, getState: get} = useStore;

/** Newer rows laid over the ones held; nothing new gives the same object, so nothing is drawn again. */
function over<T>(held: Record<string, T> | undefined, rows: T[], key: (row: T) => string): Record<string, T> {
  return held && !rows.length ? held : {...held, ...Object.fromEntries(rows.map(r => [key(r), r]))};
}
const id = (row: {id: string}) => row.id;
/** People come along with both scopes; a username only with one's own. */
const withPeople = (known: Record<string, Person>, more: Person[]) => over(known, more.map(p => ({...known[p.id], ...p})), id);

function withUser(s: State, news: UserNews): Partial<State> {
  const old = news.reset ? undefined : s;
  const prefs = over(old?.prefs, news.prefs, p => p.chat_id);
  const chats = prefs === s.prefs ? s.chats : Object.fromEntries(Object.entries(s.chats).filter(([chat]) => !prefs[chat]?.gone).map(([key, chat]) => {
    const hidden = prefs[key]?.hidden_before_seq ?? 0;
    return [key, chat.messages[0]?.seq <= hidden ? {...chat, messages: chat.messages.filter(m => m.seq > hidden), begins: true} : chat];
  }));
  return {
    userRev: news.rev, me: news.me ?? s.me, prefs, chats, people: withPeople(s.people, news.people),
    contacts: over(old?.contacts, news.contacts, c => c.id), requests: over(old?.requests, news.requests, id),
    apis: over(old?.apis, news.apis, id), machines: over(old?.machines, news.machines, id), bots: over(old?.bots, news.bots, id), given: over(old?.given, news.machine_shares ?? [], x => `${x.machine_id} ${x.user_id}`), shared: over(old?.shared, news.shared_machines ?? [], id), memory: news.memory ?? old?.memory,
    abilities: over(old?.abilities, news.abilities, id), packs: over(old?.packs, news.packs, id),
  };
}

/** Lay newer versions of messages over the ones held. What is older than the run held here is left to be read when needed. */
function merge(held: Message[], news: Message[]): Message[] {
  if (!news.length) return held;
  const from = held[0]?.seq ?? 0;
  const all = new Map(held.map(m => [m.seq, m]));
  for (const m of news) if (m.seq >= from) all.set(m.seq, m);
  return [...all.values()].sort((a, b) => a.seq - b.seq);
}

/** A part has a fixed place and is replaced as a whole; only the runs that changed get a new list. */
function withWork(old: Pick<Chat, 'runs' | 'parts' | 'dues' | 'changes' | 'drafts' | 'uses' | 'proposals' | 'offers'> | undefined, work: Work) {
  let parts = old?.parts ?? {};
  if (work.parts.length) {
    const changed = new Map<string, Map<number, RunPart>>();
    for (const part of work.parts) {
      let run = changed.get(part.run_id);
      if (!run) changed.set(part.run_id, run = new Map((parts[part.run_id] ?? []).map(p => [p.pos, p])));
      run.set(part.pos, part);
    }
    parts = {...parts, ...Object.fromEntries([...changed].map(([run, list]) => [run, [...list.values()].sort((a, b) => a.pos - b.pos)]))};
  }
  return {parts, runs: over(old?.runs, work.runs, id), dues: over(old?.dues, work.dues, d => `${d.message_id} ${d.bot_id} ${d.turn}`), changes: over(old?.changes, work.changes, id), drafts: over(old?.drafts, work.drafts, id), uses: over(old?.uses, work.uses, u => u.run_id), proposals: over(old?.proposals, work.proposals ?? [], id), offers: over(old?.offers, work.offers ?? [], id)};
}

function withChat(old: Chat | undefined, news: ChatNews, hidden: number): Chat {
  const messages = merge(old?.messages ?? [], news.messages);
  return {
    id: news.id, rev: news.rev, kind: news.kind, title: news.title, owner_id: news.owner_id, parent_id: news.parent_id ?? null, guest_until: news.guest_until ?? null, last_seq: news.last_seq, messages,
    begins: old?.begins ?? (messages[0]?.seq ?? 1) <= 1 + hidden,
    members: over(old?.members, news.members, id), bots: over(old?.bots, news.bots, id),
    group: news.group ?? old?.group ?? null, rounds: over(old?.rounds, news.rounds, r => r.root_id), slots: over(old?.slots, news.slots, r => r.bot_id), placements: over(old?.placements, news.placements, id),
    ...withWork(old, news),
  };
}

/** Everything that arrived at once, in its order. */
export const takeNews = (list: News[]) => set(s => {
  let next = s;
  for (const news of list) if (news.type === 'user') next = {...next, ...withUser(next, news)};
  const chats = list.filter(news => news.type === 'chat');
  if (!chats.length) return next;
  const all = {...next.chats}, arrived = new Set<string | undefined>();
  for (const news of chats) {
    all[news.id] = withChat(news.reset ? undefined : all[news.id], news, next.prefs[news.id]?.hidden_before_seq ?? 0);
    for (const m of news.messages) if (m.client_id) arrived.add(m.client_id);
  }
  const outbox = next.outbox.some(o => arrived.has(o.client_id)) ? next.outbox.filter(o => !arrived.has(o.client_id)) : next.outbox;
  return {...next, chats: all, people: withPeople(next.people, chats.flatMap(news => news.people)), outbox};
});

export function addOlder(key: string, before: number, older: Older) {
  set(s => {
    const chat = s.chats[key];
    if (!chat || chat.messages[0]?.seq !== before) return s;       // it was reset meanwhile
    // What came over the stream since is newer than this answer, so the rows held win per pos.
    const work = withWork(undefined, older);
    const parts: Record<string, RunPart[]> = {...work.parts};
    for (const [runId, newer] of Object.entries(chat.parts)) {
      const earlier = parts[runId];
      if (!earlier) { parts[runId] = newer; continue; }
      const merged = new Map(earlier.map(p => [p.pos, p]));
      for (const p of newer) merged.set(p.pos, p);
      parts[runId] = [...merged.values()].sort((a, b) => a.pos - b.pos);
    }
    const runs = {...work.runs, ...chat.runs}, dues = {...work.dues, ...chat.dues}, changes = {...work.changes, ...chat.changes}, drafts = {...work.drafts, ...chat.drafts}, uses = {...work.uses, ...chat.uses}, proposals = {...work.proposals, ...chat.proposals}, offers = {...work.offers, ...chat.offers};
    return {chats: {...s.chats, [key]: {...chat, messages: [...older.messages, ...chat.messages], begins: !older.more, parts, runs, dues, changes, drafts, uses, proposals, offers}}};
  });
}

export const setPref = (key: string, change: Partial<Pref>) =>
  set(s => (s.prefs[key] ? {prefs: {...s.prefs, [key]: {...s.prefs[key], ...change}}} : s));

/** Its files stay when only the words or the quote are given. */
export const setDraft = (key: string, draft: Draft | null) => set(s => {
  const {[key]: old, ...rest} = s.drafts, next = draft && {...draft, files: draft.files ?? old?.files};
  return {drafts: next && (next.text || next.quote || next.files?.length) ? {...rest, [key]: next} : rest};
});
export const setFiles = (key: string, how: (files: Attached[]) => Attached[]) => {
  const old = get().drafts[key];
  setDraft(key, {text: old?.text ?? '', quote: old?.quote, files: how(old?.files ?? [])});
};
/** The server keeps a file that was not sent for a day. What was still on its way when the page closed is lost. */
const LASTS = 23 * 3600_000;
export const keepable = (drafts: Record<string, Draft>, now = Date.now()) => Object.fromEntries(Object.entries(drafts).flatMap(([key, d]) => {
  const files = d.files?.filter(f => f.done && now - f.at < LASTS);
  return d.text || d.quote || files?.length ? [[key, {...d, files}]] : [];
}));

/** Drafts and what is not sent yet outlive a closed page, separately for each account on this device. */
const KEPT = 'fan-unsent';
let owner = '';
useStore.subscribe((s, old) => {
  if (!s.me) return;
  if (owner !== s.me.id) {
    owner = s.me.id;
    try {
      const kept = JSON.parse(localStorage.getItem(KEPT) || '{}');
      if (kept.owner === owner) set({outbox: [...kept.outbox, ...get().outbox], drafts: {...keepable(kept.drafts), ...get().drafts}});
    } catch { /* nothing usable was kept */ }
  } else if (s.outbox !== old.outbox || s.drafts !== old.drafts) {
    try { localStorage.setItem(KEPT, JSON.stringify({owner, outbox: s.outbox.filter(o => !o.doing), drafts: keepable(s.drafts)})); } catch { /* storage full or blocked */ }
  }
});
