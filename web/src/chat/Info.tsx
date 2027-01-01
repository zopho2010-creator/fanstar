import {useEffect, useState} from 'react';
import {useLocation, useNavigate} from 'react-router-dom';
import {Ellipsis} from 'lucide-react';
import {api} from '@/api';
import {BotHead, BotRows, OtherRows} from '@/pages/BotRows';
import {chatActions, removeChat} from '@/pages/ChatList';
import {editRemark, renameGroup, renameTopic} from '@/pages/names';
import {PersonProfileRows, requestFriend, usePersonInfo} from '@/pages/personParts';
import {shareWith} from '@/pages/share';
import {botOf, botsIn, chatName, closedOf, inside, isTopic, nameOf, otherOf, topicName} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {editText, pickOne} from '@/ui/edit';
import {ChatFace, Face, PersonFace} from '@/ui/Face';
import {Btn, Card, Gap, Hero, Label, Row, Toggle} from '@/ui/parts';
import {ask, attempt, Menu, openPopup, Popup, useClose} from '@/ui/popups';
import {Crew} from './Crew';
import {Quiet} from './Quiet';
import {setPrefs} from './prefs';

/** On computers it opens above the chat; phones have a page for it. */
export const openInfo = (chat: string) => openPopup(<InfoCard id={chat} />);
function InfoCard({id}: {id: string}) {
  const chat = useStore(s => s.chats[id]), close = useClose(), {pathname} = useLocation(), [from] = useState(pathname), over = !chat || pathname !== from;
  useEffect(() => { if (over) close(); }, [over]);   // eslint-disable-line react-hooks/exhaustive-deps
  return <Popup title="聊天资料" card width={420}>{chat ? <Info chat={chat} /> : null}</Popup>;
}
/** Everything about one chat. */
export function Info({chat}: {chat: Chat}) {
  const s = useStore(), bot = botOf(chat), own = bot && s.bots[bot.id] && !s.bots[bot.id].deleted ? s.bots[bot.id] : undefined;
  if (chat.kind === 'group') return <GroupInfo chat={chat} />;
  if (own) return <OwnBotInfo chat={chat} own={own} />;
  if (bot) return <OtherBotInfo chat={chat} bot={bot} />;
  return <PersonInfo chat={chat} id={otherOf(chat, s.me?.id)} />;
}

function OwnBotInfo({chat, own}: {chat: Chat; own: NonNullable<ReturnType<typeof useStore.getState>['bots'][string]>}) {
  const s = useStore(), go = useNavigate();
  return (
    <>
      <BotHead bot={own} size={72} />
      {isTopic(s, chat) ? <><Card><Row s chev t="当前话题" right={topicName(chat)} onClick={() => renameTopic(chat)} /></Card><Gap /></> : null}
      <BotRows bot={own} />
      {chat.guest_until ? null : (
        <><Gap /><Card>
          <Menu align="end" trigger={<button type="button" className="row s"><span className="rm"><span className="t">更多</span></span><Ellipsis className="i chev" /></button>} items={() => chatActions(chat, go).filter(i => i === '-' || !i || i.label !== '免打扰' && i.label !== '取消免打扰')} />
        </Card></>
      )}
    </>
  );
}

function OtherBotInfo({chat, bot}: {chat: Chat; bot: NonNullable<ReturnType<typeof botOf>>}) {
  const s = useStore(), go = useNavigate(), owner = nameOf(s, bot.owner_id);
  const sub = chat.guest_until ? `对话内容将转达给${owner}` : bot.duty || `${owner}的 Bot`;
  return (
    <>
      <Hero face={<ChatFace chat={chat} size={72} />} title={chatName(s, chat)} sub={sub} />
      <OtherRows id={bot.id} guest={Boolean(chat.guest_until)} />
      {chat.guest_until ? null : (
        <><Gap /><Card>
          <Quiet chat={chat} />
          <Menu align="end" trigger={<button type="button" className="row s"><span className="rm"><span className="t">更多</span></span><Ellipsis className="i chev" /></button>} items={() => chatActions(chat, go).filter(i => i === '-' || !i || i.label !== '免打扰' && i.label !== '取消免打扰')} />
        </Card></>
      )}
    </>
  );
}

function PersonInfo({chat, id}: {chat: Chat; id: string}) {
  const s = useStore(), {person, contact, friend, blocked, left, groups, name, said, assistant, block, askBlock, remove} = usePersonInfo(id);
  const sub = <>{[contact?.remark && person ? person.name : '', person?.username ?? '', blocked ? '已加入黑名单' : ''].filter(Boolean).join('，')}{said ? <span className="block max-w-[420px] px-4 pt-1 whitespace-pre-wrap text-ink">{said}</span> : null}</>;
  return (
    <>
      <Hero face={person ? <PersonFace name={name} avatar={person.avatar} size={72} /> : <ChatFace chat={chat} size={72} />} title={name} titleLabel="修改备注" onTitle={friend && person ? () => editRemark(person.id) : undefined} sub={sub}>
        {friend && left.length ? <Btn onClick={() => shareWith(id, left)}>分享电脑</Btn> : !friend && !blocked && person ? <Btn kind="main" onClick={() => requestFriend({id}, person.name)}>添加好友</Btn> : null}
      </Hero>
      {person ? <PersonProfileRows id={id} assistant={assistant} groups={groups} /> : null}
      <Gap />
      <Card>
        <Quiet chat={chat} />
        <Row s t="置顶" right={<Toggle on={s.prefs[chat.id]?.pinned ?? false} onChange={pinned => setPrefs(chat, {pinned})} label="置顶" />} />
      </Card>
      <Gap />
      <Card>
        <Row s danger t="删除聊天" onClick={() => void removeChat(chat)} />
        {person ? (blocked ? <Row s t="移出黑名单" onClick={() => void block(false)} /> : <Row s danger t="加入黑名单" onClick={askBlock} />) : null}
        {friend && person ? <Row s danger t="删除好友" onClick={() => void remove()} /> : null}
      </Card>
    </>
  );
}

function GroupInfo({chat}: {chat: Chat}) {
  const s = useStore(), go = useNavigate(), all = inside(chat), people = all.filter(m => m.kind === 'user').length, closed = Boolean(closedOf(s, chat));
  const group = chat.group, boss = chat.owner_id === s.me?.id && !closed, bots = botsIn(chat), path = `/groups/${chat.id}`;
  const change = (what: object) => attempt(api('PATCH', path, what));
  const onOff = (on: boolean, label: string, onChange: (on: boolean) => unknown) => (boss ? <Toggle on={on} label={label} onChange={onChange} /> : on ? '开启' : '关闭');
  const away = async (title: string, body: string, yes: string, work: () => Promise<unknown>) => { if (await ask({title, body, yes}) && await attempt(work())) go('/', {replace: true}); };
  return (
    <>
      <Hero face={<ChatFace chat={chat} size={72} />} title={chatName(s, chat)} onTitle={boss ? () => renameGroup(chat) : undefined} sub={`${people} 人，${all.length - people} 个 Bot`} />
      <Crew chat={chat} />
      <Gap />
      <Card>
        <Intro chat={chat} />
        {group ? (
          <>
            <Row s wrap t="负责人" right={group.coordinator_id ? nameOf(s, group.coordinator_id, chat) : '未设置'} chev={boss && bots.length > 0}
              onClick={boss && bots.length ? () => pickOne({title: '负责人', value: group.coordinator_id, inset: 54, list: bots.map(b => ({value: b.id, name: nameOf(s, b.id, chat), sub: chat.members[b.id]?.duty ?? undefined, lead: <Face id={b.id} chat={chat} size={32} still />})), done: coordinator_id => change({coordinator_id})}) : undefined} />
            <Row s t="仅群主可管理插件" right={onOff(group.panel_locked, '仅群主可管理插件', panel_locked => change({panel_locked}))} />
          </>
        ) : null}
      </Card>
      {group && bots.some(b => b.computer) ? (
        <>
          <Label>Bot 协作</Label>
          <Card>
            <Row s t="接力上限" right={`${group.relay_limit} 次`} chev={boss} onClick={boss ? () => pickOne({title: '接力上限', value: group.relay_limit, list: [3, 5, 10, 20, 50].map(n => ({value: n, name: `${n} 次`})), done: relay_limit => change({relay_limit})}) : undefined} />
            <Row s t="独立分支" right={onOff(group.worktrees, '独立分支', worktrees => change({worktrees}))} />
            <Row s t="共享仓库" right={group.repo || '未设置'} chev={boss}
              onClick={boss ? () => editText({title: '共享仓库', value: group.repo ?? '', max: 500, empty: true, type: 'url', hint: 'https://… 或 git@…', save: repo => api('PATCH', path, {repo: repo || null})}) : undefined} />
          </Card>
        </>
      ) : null}
      <Gap />
      <Card>
        <Quiet chat={chat} />
        <Row s t="置顶" right={<Toggle on={s.prefs[chat.id]?.pinned ?? false} onChange={pinned => setPrefs(chat, {pinned})} label="置顶" />} />
      </Card>
      <Gap />
      <Card>
        <Row s danger t="删除聊天" onClick={() => void removeChat(chat)} />
        {!closed && group ? (
          boss ? <Row s danger t="删除群聊" onClick={() => void away('删除群聊？', '所有成员将被移出，聊天记录将删除且不能恢复。', '删除', () => api('DELETE', path))} />
            : <Row s danger t="退出群聊" onClick={() => void away('退出群聊？', '你添加的 Bot 将一同退出。', '退出', () => api('DELETE', `${path}/members/user/${s.me?.id}`))} />
        ) : null}
      </Card>
    </>
  );
}

/** What the group is for: its owner writes it, everybody and every Bot in it reads it. */
function Intro({chat}: {chat: Chat}) {
  const s = useStore(), text = chat.group?.goal ?? '', boss = chat.owner_id === s.me?.id && !closedOf(s, chat);
  const open = () => (boss ? editText({title: '群简介', value: text, max: 1000, lines: 7, empty: true, note: '群成员和 Bot 可见。', save: goal => api('PATCH', `/groups/${chat.id}`, {goal})})
    : openPopup(<Popup title="群简介"><p className="px-2.5 pb-4 whitespace-pre-wrap select-text wrap-anywhere">{text}</p></Popup>));
  return <Row s chev={boss || Boolean(text)} t="群简介" sub={text.split('\n')[0] || undefined} right={text ? undefined : '未填写'} onClick={boss || text ? open : undefined} />;
}
