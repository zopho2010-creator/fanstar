import {useMemo, type ReactNode} from 'react';
import {useNavigate} from 'react-router-dom';
import {Monitor} from 'lucide-react';
import {newBot} from '@/pages/BotForm';
import {AppIcon} from '@/panel/AppIcon';
import type {BotCard, CardPart, ComponentCard, MachineCard, Part, TaskCard} from '@/protocol';
import {botOf} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {BotFace} from '@/ui/Face';
import {Btn, Row, Sq} from '@/ui/parts';
import {openProfile} from './avatar';
import {Chip, CommandChip, useBotCommands, useCallable} from './chips';
import {HandoverCardView} from './Handover';
import {EVERYONE, piecesOf} from './mentions';

// What a message holds besides files: words with what is in them, and cards.

const NOBODY: string[] = [];
/** Plain text with links, the names of those who were called and what a Bot was told to run. A message still on its way is from me. */
export function Words({chat, text, mentions = NOBODY, from}: {chat: Chat; text: string; mentions?: string[]; from?: string}) {
  const me = useStore(s => s.me?.id), go = useNavigate(), sender = from ?? me, people = useCallable(chat, mentions), pieces = useMemo(() => piecesOf(text, people), [text, people]);
  // Only the owner of a Bot runs commands with it. What its program has is known for mine; of others the owner knew what they wrote.
  const slash = pieces.find(p => p.command), bot = slash && chat.bots[slash.of ?? botOf(chat)?.id ?? ''], theirs = bot && bot.owner_id === sender ? bot : undefined, own = theirs?.owner_id === me;
  const known = useBotCommands(chat, theirs?.id, own), command = known?.find(c => c.name.toLowerCase() === slash?.command?.toLowerCase()), runs = theirs && (own ? command : true);
  return <>{pieces.map((p): ReactNode => (p.who ? <Chip key={p.from} me={p.who === me || (p.who === 'all' && sender !== me)} onClick={p.who === me || p.who in EVERYONE || chat.kind !== 'group' ? undefined : () => openProfile(chat.id, p.who!, undefined, go)}>{p.text}</Chip>
    : p.command && runs ? <CommandChip key={p.from} name={p.command} skill={command?.skill} />
    : p.link ? <a key={p.from} href={p.text} target="_blank" rel="noopener noreferrer">{p.text}</a> : p.text))}</>;
}
function GivenTask({chat, card}: {chat: Chat; card: TaskCard}) {
  const go = useNavigate(), open = `/chat/${chat.id}/c/${card.place}/i/${card.id}`;
  return <div className="card w-[280px] max-w-full"><Row s wrap chev lead={<AppIcon of={card} size={32} />} t={card.name} label={card.name} onClick={() => go(open)} /></div>;
}
function SharedComponent({card, from}: {card: ComponentCard; from?: string | null}) {
  const go = useNavigate(), open = `/components/${card.id}?v=${card.version}&from=${from ?? ''}`;
  return (
    <div className="card w-[280px] max-w-full"><Row s lead={<AppIcon of={card} size={40} />} t={card.name} sub={card.text || '分享的插件'} right={<Btn kind="soft" size="sm" onClick={() => go(open)}>查看</Btn>} label={card.name} onClick={() => go(open)} /></div>
  );
}
/** From before computers were shared instead of Bots. */
function SharedBot({card}: {card: BotCard}) {
  return (
    <div className="card w-[280px] max-w-full"><div className="row s">
      <BotFace shape={card.shape} color={card.color} size={40} /><span className="rm"><span className="t">{card.name}</span><span className="sub">{card.text || '分享的 Bot'}</span></span>
    </div></div>
  );
}
/** A friend lets me have Bots on their computer. */
function LentMachine({card}: {card: MachineCard}) {
  const go = useNavigate(), at = useStore(s => s.shared[card.id]);
  return (
    <div className="card w-[280px] max-w-full"><div className="row s">
      <Sq icon={Monitor} /><span className="rm"><span className="t">{at?.name ?? card.name}</span><span className="sub">{at?.revoked ? '已停止分享' : card.text}</span></span>
      {at && !at.revoked ? <span className="right"><Btn kind="soft" size="sm" onClick={() => newBot(go, at)}>新建 Bot</Btn></span> : null}
    </div></div>
  );
}

/** `from`: who sent the message they are in. */
export function Cards({parts, chat, from}: {parts: Part[]; chat: Chat; from?: string | null}) {
  const cards = parts.filter((p): p is CardPart => p.kind === 'card');
  return <>{cards.map(card => (card.type === 'bot' ? <SharedBot key={card.id} card={card} /> : card.type === 'machine' ? <LentMachine key={card.id} card={card} /> : card.type === 'task' ? <GivenTask key={card.id} chat={chat} card={card} /> : card.type === 'handover' ? <HandoverCardView key={card.id} card={card} /> : <SharedComponent key={card.id} card={card} from={from} />))}</>;
}
