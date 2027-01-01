import {useNavigate, useParams} from 'react-router-dom';
import {FileDiff} from 'lucide-react';
import {api} from '@/api';
import {OwnFace} from '@/pages/BotRows';
import {renameBot} from '@/pages/names';
import {pickDirectory} from '@/pages/Directory';
import {closedOf, fileName, inside, keptIn, nameOf, PERMISSIONS, runOf, settingsOf, sizeIn, useBotState, useContext} from '@/sync/select';
import type {Harness, Permission} from '@/protocol';
import {useStore, type Chat} from '@/sync/store';
import {editText} from '@/ui/edit';
import {Face} from '@/ui/Face';
import {Btn, Card, Empty, Gap, Hero, Label, Page, Row, Sq, Toggle} from '@/ui/parts';
import {ask, attempt, openPopup, Popup, useBusy} from '@/ui/popups';
import {openHandover} from './Handover';
import {putOut} from './Crew';
import {openContents} from '@/panel/context';
import {compact, limitText, pickLimit} from './compact';
import {openToAll, pickModel, pickPermission} from './pickers';

/** What members can have it do once the permission is theirs as well. */
const forMembersText = (mode: Permission, who: string) => ({read: '成员可查看电脑上的文件，不能修改', ask: `成员修改文件和运行命令前需${who}确认`, edits: `成员可修改文件，运行命令前需${who}确认`, full: '成员可修改文件和运行命令，无需确认'})[mode];

/** What is left to them without it. */
const withoutText = (harness: Harness | null | undefined) => harness?.rooms ? '成员可聊天和使用插件，不能使用 MCP' : !keptIn(harness) ? `${harness?.name} 暂不支持，关闭时成员无法使用` : '成员可与 Bot 聊天，不能运行命令';

/** A Bot of a group: only what concerns this group. */
export default function GroupBotPage() {
  const {id = '', bot = ''} = useParams(), chat = useStore(s => s.chats[id]);
  return chat?.bots[bot] ? <One chat={chat} id={bot} /> : <Page up={`/chat/${id}`}><Empty>未找到该 Bot</Empty></Page>;
}
function One({chat, id}: {chat: Chat; id: string}) {
  const s = useStore(), go = useNavigate(), bot = chat.bots[id], state = useBotState(bot, chat), run = runOf(chat, id), slot = chat.slots[id], [busy, start] = useBusy();
  const own = bot.owner_id === s.me?.id, boss = chat.owner_id === s.me?.id, set = settingsOf(chat, id), name = nameOf(s, id, chat), here = inside(chat).some(m => m.id === id), path = `/chats/${chat.id}/bots/${id}`;
  const closed = closedOf(s, chat), memberDuty = chat.members[id]?.duty ?? '', directory = slot?.directory ?? s.bots[id]?.directory, leads = chat.group?.coordinator_id === id;
  const repo = chat.group?.repo, showConsentAction = Boolean(repo && bot.computer && !boss && own), showConsentStatus = Boolean(repo && bot.computer && boss && !own);
  const agreed = Boolean(repo && slot?.repo === repo), shared = slot?.shared, showRepoCard = Boolean(showConsentAction || showConsentStatus || shared);
  const used = useContext(chat, id), usual = bot.context_limit, itself = bot.harness?.shortens, size = sizeIn(s, chat, id);

  const leave = async () => {
    if (await putOut(chat, {id, kind: 'bot'})) go(`/chat/${chat.id}`, {replace: true});
  };
  const agreeRepo = async () => {
    if (!repo) return;
    if (!await ask({title: '允许推送到群仓库？', body: `每轮结束后，${name} 会将工作目录的提交推送到：${repo}。请确认该仓库可信。`, yes: '同意', danger: false})) return;
    await attempt(api('PATCH', path, {repo}), '已同意推送到群仓库');
  };
  const showDetail = () => {
    if (!shared?.detail) return;
    openPopup(<Popup title="推送详情" width={640}><div className="box"><div className="code">{shared.detail}</div></div></Popup>);
  };
  // On the computer of a friend who does not allow commands there is nothing to pass on.
  const lent = own && s.bots[id]?.lent ? s.shared[s.bots[id]?.machine_id ?? ''] : undefined, canRun = bot.computer && (!lent || lent.level === 'commands'), others = inside(chat).some(m => m.kind === 'user' && m.id !== bot.owner_id);
  const forMembers = async (for_members: boolean) => {
    if (for_members && set.permission === 'full' && !await openToAll(name)) return;
    await attempt(api('PATCH', path, {for_members}));
  };
  const mineBot = own ? s.bots[id] : undefined;
  const partPath = `/groups/${chat.id}/members/bot/${id}`;

  return (
    <Page up={`/chat/${chat.id}`}>
      <Hero face={mineBot ? <OwnFace bot={mineBot} size={72} /> : <Face id={id} chat={chat} size={72} />} title={name} onTitle={mineBot && (() => renameBot(mineBot))} sub={state.text ? <span className={state.tone}>{state.text}</span> : memberDuty || (own ? s.bots[id]?.duty : '') || `${nameOf(s, bot.owner_id, chat)}的 Bot`}>
        {run ? <Btn disabled={busy || run.stop_requested} onClick={() => void start(() => attempt(api('POST', `/runs/${run.id}/stop`)))}>停止</Btn> : null}
        <Btn onClick={() => go(`/bot/${id}`)}>查看名片</Btn>
      </Hero>
      <Card>
        <Row s t="群内身份" right={memberDuty || '未填写'} chev={boss}
          onClick={boss ? () => editText({title: '群内身份', value: memberDuty, max: 2000, empty: true, lines: 4, hint: '例如：只做页面', save: duty => api('PATCH', partPath, {duty: duty || null})}) : undefined} />
        {own ? <Row s chev t="群内记忆" right={s.memory?.bots[`${chat.id}/${id}`] ? `${s.memory.bots[`${chat.id}/${id}`]} 条` : '暂无'} to={`/chat/${chat.id}/bot/${id}/memory`} /> : null}
        {boss ? <Row s t="负责人" right={<Toggle on={leads} label="负责人" disabled={!here} onChange={on => attempt(api('PATCH', `/groups/${chat.id}`, {coordinator_id: on ? id : null}))} />} /> : leads ? <Row s t="负责人" right="是" /> : null}
      </Card>
      <Label>运行</Label>
      <Card>
        <Row s t="模型" right={set.modelText} chev={own} onClick={own ? () => pickModel(chat.id, id) : undefined} />
        {bot.computer ? <Row s t="操作权限" right={PERMISSIONS[set.permission][0]} chev={own} onClick={own ? () => pickPermission(chat.id, id) : undefined} /> : null}
        {canRun && others ? <Row s wrap t="允许群成员操作电脑" sub={!slot?.for_members ? withoutText(bot.harness) : forMembersText(set.permission, own ? '你' : '主人')} right={<Toggle on={Boolean(slot?.for_members)} disabled={!own} label="允许群成员操作电脑" onChange={on => void forMembers(on)} />} /> : null}
        {own && bot.computer && !s.bots[id]?.lent ? <Row s chev t="目录" right={directory ? fileName(directory) : '独立文件夹'} onClick={() => pickDirectory({machine: s.bots[id]?.machine_id ?? '', value: directory ?? null, none: '使用 Bot 默认目录', done: value => attempt(api('PATCH', path, {directory: value}))})} /> : null}
        {used ? <Row s t="上下文" right={used.text} chev={own} onClick={own ? () => openContents(chat.id, id) : undefined} /> : null}
        <Row s t="自动压缩" right={limitText(slot?.context_limit ?? usual, size, itself)} chev={boss}
          onClick={boss ? () => pickLimit({value: slot?.context_limit, usual, size, itself, save: context_limit => attempt(api('PATCH', partPath, {context_limit}))}) : undefined} />
        {own ? <Row s wrap t="允许群成员查看额度" sub="不显示账户" right={<Toggle on={Boolean(slot?.show_quota)} label="允许群成员查看额度" onChange={show_quota => attempt(api('PATCH', path, {show_quota}))} />} /> : null}
      </Card>
      {showRepoCard ? (
        <>
          <Label>共享仓库</Label>
          <Card>
            {showConsentAction ? (
              agreed ? (
                <Row s wrap t="允许推送到群仓库" sub={repo} right={<Toggle on={true} label="允许推送到群仓库" onChange={on => { if (!on) void attempt(api('PATCH', path, {repo: null}), '已撤回同意'); }} />} />
              ) : (
                <Row s wrap t="允许推送到群仓库" sub={slot?.repo ? `仓库地址已改为 ${repo}，需要重新同意` : repo} right={<Btn kind="soft" size="sm" onClick={() => void agreeRepo()}>同意</Btn>} />
              )
            ) : showConsentStatus ? (
              <Row s wrap t="推送到群仓库" sub={agreed ? '主人已同意' : slot?.repo ? '仓库地址已变更，等待主人重新同意' : '等待主人同意'} />
            ) : null}
            {shared ? (
              <Row s wrap t="最近一次推送" sub={shared.pushed ? (shared.branch ? `已推送到 ${shared.branch}` : '已推送') : (shared.trouble || '推送失败')}
                right={shared.pushed ? <span className="good">成功</span> : <span className="bad">失败</span>}
                chev={!shared.pushed && Boolean(shared.detail)} onClick={!shared.pushed && shared.detail ? showDetail : undefined} />
            ) : null}
          </Card>
        </>
      ) : null}
      {bot.computer ? <><Label>改动</Label>
      <Card inset={54}><Row s chev lead={<Sq icon={FileDiff} />} t="文件" sub={slot?.branch && (slot.branch.files || slot.branch.ahead) ? `${slot.branch.files} 个文件未合并` : '无未合并的改动'} to={`/chat/${chat.id}/changes/${id}`} /></Card></> : null}
      <Gap />
      {here ? (
        <Card>
          {!closed ? <Row s t="转交给其他 Bot" onClick={() => openHandover({chat, fromBot: id, onDone: target => { if (target && target !== chat.id) go(`/chat/${target}`); }})} /> : null}
          {(boss || own) && !slot?.fresh ? <Row s t="压缩上下文" onClick={() => void compact(chat, id)} /> : null}
          {boss || own ? <Row s danger t="移出群聊" sub="未合并的改动会保留" onClick={() => void leave()} /> : null}
        </Card>
      ) : null}
    </Page>
  );
}
