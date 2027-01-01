import {useMemo, useState} from 'react';
import {useNavigate} from 'react-router-dom';
import {api, randomId} from '@/api';
import {useLoad} from '@/lib/load';
import type {HandoverCard, Proposal} from '@/protocol';
import {botsIn, chatName, findBot, nameOf, runOf} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {BotFace, Face} from '@/ui/Face';
import {Btn, Card, Chosen, Empty, Label, Row, Seg, Toggle} from '@/ui/parts';
import {attempt, notify, openPopup, Popup, useBusy, useClose} from '@/ui/popups';

interface Preview { text: string; messages: number; files: number }

export interface HandoverInit {
  chat: Chat;
  fromBot: string;
  toBot?: string;
  note?: string;
  proposalId?: string;
  onDone?: (targetChatId: string) => void;
}

/** Alone with a Bot all of it goes along; the server cuts what is too long. */
const ALL = 400;
const MESSAGE_OPTIONS = [[0, '不附带'], [10, '10 条'], [30, '30 条'], [ALL, '全部']] as const;

export function openHandover(init: HandoverInit) {
  openPopup(<HandoverBox {...init} />);
}

interface Target { id: string; name: string; sub: string; here: boolean }
/** `chat`: they are members of it, and look the way they do there. */
function Targets({title, list, chat, picked, pick}: {title: string; list: Target[]; chat?: Chat; picked: string; pick: (id: string) => void}) {
  if (!list.length) return null;
  return (
    <div>
      <div className="dim small px-2 pb-1.5">{title}</div>
      <Card inset={54}>{list.map(x => <Row s key={x.id} lead={<Face id={x.id} chat={chat} size={32} still />} t={x.name} sub={x.sub} right={picked === x.id ? <Chosen /> : null} onClick={() => pick(x.id)} />)}</Card>
    </div>
  );
}
function HandoverBox({chat, fromBot, toBot, note: initialNote = '', proposalId, onDone}: HandoverInit) {
  const s = useStore(), close = useClose(), [busy, start] = useBusy();
  const [messages, setMessages] = useState<number>(chat.kind === 'group' ? 30 : ALL), [changes, setChanges] = useState(true), [note, setNote] = useState(initialNote);
  const working = Boolean(runOf(chat, fromBot)), [stop, setStop] = useState(false);

  const candidates = useMemo(() => {
    const inGroup = chat.kind === 'group' ? botsIn(chat).filter(b => b.id !== fromBot) : [];
    const inGroupIds = new Set(inGroup.map(b => b.id));
    const mine = Object.values(s.bots).filter(b => !b.deleted && !b.archived && b.id !== fromBot && !inGroupIds.has(b.id));
    return {
      here: inGroup.map(b => ({id: b.id, name: nameOf(s, b.id, chat), sub: chat.members[b.id]?.duty ?? '', here: true})),
      other: mine.map(b => ({id: b.id, name: nameOf(s, b.id), sub: b.duty, here: false})),
    };
  }, [s, chat, fromBot]);

  const allTargets = [...candidates.here, ...candidates.other];
  const [picked, setPicked] = useState(() => (toBot && allTargets.some(t => t.id === toBot) ? toBot : allTargets[0]?.id ?? ''));
  const target = allTargets.find(t => t.id === picked);
  const {data, error, loading} = useLoad<Preview>(`/chats/${chat.id}/bots/${fromBot}/handover?messages=${messages}&changes=${changes}`);
  const fromName = nameOf(s, fromBot, chat);
  const ready = Boolean(picked && allTargets.some(t => t.id === picked) && !busy);

  const send = () => {
    if (!ready) return;
    void start(async () => {
      let targetChat = '';
      const ok = await attempt(
        api<{chat_id: string}>('POST', `/chats/${chat.id}/bots/${fromBot}/handover`, {
          to: picked,
          note: note.trim(),
          messages,
          changes,
          stop: working && stop,
          ...(proposalId ? {proposal: proposalId} : {}),
          client_id: randomId(),
        }).then(r => { targetChat = r.chat_id; }),
      );
      if (!ok) return;
      close();
      notify(target?.here ? `已转交给${target.name}` : `已转交给${target?.name ?? '对方'}`, {tone: 'good'});
      onDone?.(targetChat);
    });
  };

  return (
    <Popup title={chat.kind === 'group' ? `转交${fromName}的工作` : `转交“${chatName(s, chat)}”`} width={540} action={<Btn kind="main" disabled={!ready} onClick={send}>转交</Btn>}>
      <div className="flex flex-col gap-3 pb-2">
        {allTargets.length ? (
          <>
            <Targets title="本群的 Bot" list={candidates.here} chat={chat} picked={picked} pick={setPicked} />
            <Targets title={candidates.here.length ? '其他 Bot' : '选择 Bot'} list={candidates.other} picked={picked} pick={setPicked} />
          </>
        ) : <Empty>暂无可转交的 Bot</Empty>}

        <div>
          <div className="dim small px-2 pb-1.5">附带消息</div>
          <Seg value={messages} list={MESSAGE_OPTIONS} onChange={setMessages} />
        </div>

        <Card>
          <Row s t="附带已修改的文件和分支" right={<Toggle on={changes} label="附带已修改的文件和分支" onChange={setChanges} />} />
          {working ? <Row s t={`停止${fromName}的当前任务`} sub="转交后将不再继续" right={<Toggle on={stop} label={`停止${fromName}的当前任务`} onChange={setStop} />} /> : null}
        </Card>

        <div>
          <div className="dim small px-2 pb-1.5">留言</div>
          <textarea className="field" rows={3} maxLength={4000} value={note} onChange={e => setNote(e.target.value)} placeholder="例如：请接着完成剩下的部分" aria-label="留言" />
        </div>

        <div>
          <div className="dim small flex items-center justify-between px-2 pb-1.5">
            <span>发送内容预览</span>
            {data ? <span>{data.messages} 条消息，{data.files} 个文件</span> : null}
          </div>
          {error ? <p className="bad small px-2">{error.message}</p>
            : loading && !data ? <div className="box dim small">正在生成预览</div>
            : data?.text ? <div className="box max-h-[220px] overflow-y-auto"><div className="code">{data.text}</div></div>
            : <div className="box dim small">无附带内容，仅发送留言</div>}
        </div>
      </div>
    </Popup>
  );
}

/** A Bot's suggestion below its reply: hand over directly, edit first, or ignore. */
export function HandoverProposal({chat, proposal}: {chat: Chat; proposal: Proposal}) {
  const s = useStore(), go = useNavigate(), [busy, start] = useBusy();
  const toBot = chat.bots[proposal.to_bot] ?? findBot(s, proposal.to_bot, chat);
  const toName = toBot ? nameOf(s, proposal.to_bot, chat) : '其他 Bot';
  const here = chat.kind === 'group' && Boolean(chat.members[proposal.to_bot] && !chat.members[proposal.to_bot].left);
  const navigateTo = (targetChatId: string) => { if (targetChatId && targetChatId !== chat.id) go(`/chat/${targetChatId}`); };

  const accept = () => void start(async () => {
    let targetChat = '';
    const ok = await attempt(
      api<{chat_id: string}>('POST', `/chats/${chat.id}/bots/${proposal.bot_id}/handover`, {
        to: proposal.to_bot,
        note: proposal.note,
        messages: chat.kind === 'group' ? 30 : ALL,
        changes: true,
        stop: false,
        proposal: proposal.id,
        client_id: randomId(),
      }).then(r => { targetChat = r.chat_id; }),
    );
    if (!ok) return;
    notify(`已转交给${toName}`, {tone: 'good'});
    navigateTo(targetChat);
  });

  const edit = () => openHandover({
    chat,
    fromBot: proposal.bot_id,
    toBot: proposal.to_bot,
    note: proposal.note,
    proposalId: proposal.id,
    onDone: navigateTo,
  });

  const ignore = () => void start(async () => { await attempt(api('POST', `/proposals/${proposal.id}/ignore`)); });

  return (
    <div className="ask">
      <div className="flex items-center gap-2.5 px-1">
        {toBot ? <BotFace shape={toBot.shape} color={toBot.color} size={32} still /> : null}
        <div className="min-w-0 flex-1">
          <b>提议转交给{toName}</b>
          {!here ? <p className="mt-0.5">将在与{toName}的私聊中新建话题</p> : null}
        </div>
      </div>
      {proposal.note ? <p className="mt-2 whitespace-pre-wrap">{proposal.note}</p> : null}
      <div className="mt-3.5 flex flex-wrap gap-2">
        <Btn kind="main" size="sm" disabled={busy || !toBot} onClick={accept}>转交</Btn>
        <Btn size="sm" disabled={busy} onClick={edit}>编辑后转交</Btn>
        <Btn kind="text" size="sm" disabled={busy} onClick={ignore}>忽略</Btn>
      </div>
    </div>
  );
}

/** A handover packet already posted as a message card. */
export function HandoverCardView({card}: {card: HandoverCard}) {
  const meta = [card.messages ? `${card.messages} 条消息` : '', card.files ? `${card.files} 个文件` : ''].filter(Boolean).join('，') || '交接内容';
  const show = () => openPopup(
    <Popup title={`来自${card.name}的交接`} width={640}>
      <div className="pb-2">
        <Label>{meta}</Label>
        {card.text ? <div className="box"><div className="code">{card.text}</div></div> : <Empty>无附带内容</Empty>}
      </div>
    </Popup>,
  );
  return (
    <div className="card w-[280px] max-w-full">
      <Row s lead={<BotFace shape={card.shape} color={card.color} size={36} still />} t={`来自${card.name}的交接`} sub={meta} right={card.text ? <Btn kind="soft" size="sm" onClick={show}>查看</Btn> : undefined} onClick={card.text ? show : undefined} />
    </div>
  );
}
