import {useState} from 'react';
import {api} from '@/api';
import type {Harness, Permission} from '@/protocol';
import {effortName, nameOf, PERMISSIONS, settingsOf} from '@/sync/select';
import {useStore} from '@/sync/store';
import {Card, Chosen, Label, Row, Seg} from '@/ui/parts';
import {ask, attempt, openPopup, Popup, useClose} from '@/ui/popups';

// Choosing a model and what is asked before acting: the same two lists for a Bot itself and for one chat.

/** Programs name the newest ones first. */
const FIRST = 4;
/** What a program would take by itself is not a choice of its own. */
const real = <T extends {id: string}>(list: T[]) => list.filter(x => x.id !== 'default');
/** Which model and how hard it thinks: the first ones here, all others one step further. */
export function ModelBox({title, harness, model, effort, onChange}: {title: string; harness: Harness | null | undefined; model: string | null; effort: string | null; onChange: (change: {model?: string; effort?: string}) => void}) {
  const [older, setOlder] = useState(false), models = real(harness?.models ?? []), efforts = real(harness?.efforts ?? []);
  // A page of its own for a single one would be a detour.
  const cut = models.length > FIRST + 1 ? FIRST : models.length, rest = models.slice(cut), other = rest.find(m => m.id === model);
  const rows = (list: typeof models, then?: () => void) => list.map(m => <Row s key={m.id} t={m.name} right={m.id === model ? <Chosen /> : null} onClick={() => { onChange({model: m.id}); then?.(); }} />);
  if (older) return <Popup title="更多模型" back={() => setOlder(false)}><div className="pb-2"><Card>{rows(rest, () => setOlder(false))}</Card></div></Popup>;
  return (
    <Popup title={title}>
      {harness?.models.length ? (
        <div className="pb-2">
          <Card>{rows(models.slice(0, cut))}{rest.length ? <Row s chev t="更多模型" right={other?.name} onClick={() => setOlder(true)} /> : null}</Card>
          {efforts.length ? (
            <><Label>推理强度</Label>
              <Seg className="flex-wrap" value={effort} list={efforts.map(e => [e.id, effortName(e)] as const)} onChange={effort => onChange({effort})} /></>
          ) : null}
        </div>
      ) : <p className="words py-4">{harness?.state === 'checking' ? '正在读取可用模型' : '无法读取可用模型，请在电脑在线时重试'}</p>}
    </Popup>
  );
}
/** Members of a group may have a Bot do anything on the computer it runs on: said once, before it becomes so. */
export const openToAll = (name: string) => ask({title: '允许群成员完全访问？', body: `本群所有成员（包括以后加入的）都能通过${name}直接操作运行它的电脑，包括其中的文件和已登录的账户，且不再请求确认。`, yes: '允许'});
/** `full`: asked instead of the usual question before full access. */
export function PermissionList({harness, value, onChange, full}: {harness: Harness | null | undefined; value: Permission; onChange: (value: Permission) => void; full?: () => Promise<boolean>}) {
  const pick = async (mode: Permission) => {
    if (mode === value) return;
    if (mode === 'full' && !await (full?.() ?? ask({title: '切换到完全访问？', body: '修改文件和运行命令将不再请求确认，并可访问这台电脑上的全部内容。', yes: '切换'}))) return;
    onChange(mode);
  };
  const can = harness?.permissions.length ? harness.permissions : (Object.keys(PERMISSIONS) as Permission[]);
  return <Card>{can.map(mode => <Row s wrap key={mode} t={PERMISSIONS[mode][0]} danger={mode === 'full'} sub={PERMISSIONS[mode][1]} right={mode === value ? <Chosen /> : null} onClick={() => void pick(mode)} />)}</Card>;
}

const change = (chat: string, bot: string, what: object) => attempt(api('PATCH', `/chats/${chat}/bots/${bot}`, what));
export const pickModel = (chat: string, bot: string) => { openPopup(<ModelHere chat={chat} bot={bot} />); };
export const pickPermission = (chat: string, bot: string) => { openPopup(<PermissionHere chat={chat} bot={bot} />); };
function ModelHere({chat: id, bot}: {chat: string; bot: string}) {
  const chat = useStore(s => s.chats[id]);
  if (!chat) return null;
  const {model, effort} = settingsOf(chat, bot), look = chat.bots[bot], harness = look?.harness;
  const usual = {model: look?.model ?? harness?.model, effort: look?.effort ?? harness?.effort};
  // What the Bot uses anyway is not kept here: the chat goes on following the Bot.
  const pick = (what: {model?: string; effort?: string}) => change(id, bot, Object.fromEntries(Object.entries(what).map(([key, value]) => [key, value === usual[key as keyof typeof usual] ? null : value])));
  return <ModelBox title={chat.group ? '模型' : '当前模型'} harness={harness} model={model} effort={effort} onChange={what => void pick(what)} />;
}
function PermissionHere({chat: id, bot}: {chat: string; bot: string}) {
  const chat = useStore(s => s.chats[id]), name = useStore(s => nameOf(s, bot, s.chats[id])), close = useClose();
  if (!chat) return null;
  return <Popup title="操作权限"><PermissionList harness={chat.bots[bot]?.harness} value={settingsOf(chat, bot).permission} full={chat.group && chat.slots[bot]?.for_members ? () => openToAll(name) : undefined} onChange={permission => void change(id, bot, {permission}).then(ok => { if (ok) close(); })} /></Popup>;
}
