import {useState} from 'react';
import {useNavigate, useParams} from 'react-router-dom';
import {Folder as FolderIcon, FolderPlus, Monitor, Plus, X} from 'lucide-react';
import {api} from '@/api';
import type {Folder, Harness, Level, Machine, MachineShare} from '@/protocol';
import {fileName, folderOf, nameOf, sharesOf, useFriends, useMyMachines} from '@/sync/select';
import {useStore} from '@/sync/store';
import {pickOne} from '@/ui/edit';
import {PersonFace} from '@/ui/Face';
import {Btn, Card, Empty, Gap, Ic, Label, Page, Row, Sq, Tick, Toggle} from '@/ui/parts';
import {ask, attempt, notify, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {pickDirectory} from './Directory';

// A computer is shared, never a Bot: the friend has Bots of their own there. How many and what they do is not shown to its owner.

type Given = Pick<MachineShare, 'harnesses' | 'level' | 'folders' | 'show_quota'>;
export const LEVELS: Array<[Level, string, string]> = [
  ['workspace', '仅自己的文件夹', '在单独的文件夹里读写，不能访问你的文件'], ['folders', '再加上指定目录', '每个目录可设为只读或可读写'], ['commands', '允许运行命令', '相当于可访问这台电脑上的全部文件'],
];
const levelText = (x: Pick<Given, 'level' | 'folders'>) => (x.level === 'folders' ? `自己的文件夹和 ${x.folders.length} 个目录` : LEVELS.find(l => l[0] === x.level)?.[1] ?? '');
const programsOf = (m: Machine, x: Pick<Given, 'harnesses'>) => x.harnesses.map(id => m.harnesses.find(h => h.id === id)?.name ?? id).join('、');
/** One that cannot be kept inside folders is only given together with commands. */
const fits = (h: Harness | undefined, level: Level) => level === 'commands' || h?.ranges !== false;
const NO_RANGE = '不能限制可访问的文件，仅在允许运行命令时可用';
const put = (m: Machine, user: string, given: Given) => api('PUT', `/machines/${m.id}/shares/${user}`, given);
const sure = (name: string) => ask({title: `允许${name}运行命令？`, body: '命令可读写这台电脑上的全部文件，不限于所选目录。', yes: '允许'});

function Programs({machine, given, change}: {machine: Machine; given: Given; change: (harnesses: string[]) => void}) {
  const shown = machine.harnesses.filter(h => !h.hidden || given.harnesses.includes(h.id));
  return <Card>{shown.map(h => { const on = given.harnesses.includes(h.id), able = on || fits(h, given.level); return <Row s wrap key={h.id} t={h.name} sub={able ? undefined : NO_RANGE} right={<Toggle on={on} disabled={!able} label={h.name} onChange={next => change(next ? [...given.harnesses, h.id] : given.harnesses.filter(x => x !== h.id))} />} />; })}{shown.length ? null : <Row s t={<span className="dim">未找到可用程序</span>} />}</Card>;
}
function Files({machine, given, change}: {machine: Machine; given: Given; change: (what: Partial<Given>) => void}) {
  const {level, folders} = given, set = (folders: Folder[]) => change({folders});
  // Programs that do not go with it are left out.
  const choose = (level: Level) => change({level, harnesses: given.harnesses.filter(id => fits(machine.harnesses.find(h => h.id === id), level))});
  return (
    <>
      <Card inset={44}>{LEVELS.map(([key, title, words]) => <Row s wrap key={key} lead={<Tick on={level === key} />} t={title} sub={words} onClick={() => choose(key)} />)}</Card>
      {level === 'folders' ? (
        <><Label>目录</Label><Card inset={54}>
          {folders.map(f => <Row s key={f.path} lead={<Sq icon={FolderIcon} />} t={fileName(f.path)} sub={folderOf(f.path)}
            right={<><Btn size="sm" onClick={() => set(folders.map(x => (x === f ? {...x, write: !x.write} : x)))}>{f.write ? '可读写' : '只读'}</Btn><Ic icon={X} label={`移除 ${fileName(f.path)}`} onClick={() => set(folders.filter(x => x !== f))} /></>} />)}
          <Row s lead={<Sq icon={FolderPlus} />} t={<span className="tint">添加目录</span>} label="添加目录" onClick={() => pickDirectory({machine: machine.id, value: null, none: '', only: true, done: path => { if (path && !folders.some(f => f.path === path)) set([...folders, {path, write: false}]); }})} />
        </Card></>
      ) : null}
    </>
  );
}
const whole = (g: Given) => g.harnesses.length > 0 && (g.level !== 'folders' || g.folders.length > 0);
const tidy = (g: Given): Given => ({...g, folders: g.level === 'folders' ? g.folders : []});
const Who = ({user}: {user: string}) => { const s = useStore(), name = nameOf(s, user); return <Row lead={<PersonFace name={name} avatar={s.people[user]?.avatar} size={44} />} t={name} />; };

/** To begin with: one program, and nothing but a folder of their own. */
function ShareBox({machine: m, user}: {machine: Machine; user: string}) {
  const name = useStore(s => nameOf(s, user)), close = useClose(), [busy, run] = useBusy(), first = m.harnesses.find(h => !h.hidden && h.state === 'ready' && fits(h, 'workspace')) ?? m.harnesses.find(h => !h.hidden && fits(h, 'workspace'));
  const [given, setGiven] = useState<Given>({harnesses: first ? [first.id] : [], level: 'workspace', folders: [], show_quota: false}), change = (what: Partial<Given>) => setGiven(old => ({...old, ...what}));
  const share = () => void run(async () => { if ((given.level !== 'commands' || await sure(name)) && await attempt(put(m, user, tidy(given)), `已分享给${name}`)) close(); });
  return (
    <Popup title={`分享 ${m.name}`} action={<Btn kind="main" disabled={busy || !whole(given)} onClick={share}>分享</Btn>}>
      <div className="pb-2">
        <Who user={user} />
        <Label>可用的程序</Label><Programs machine={m} given={given} change={harnesses => change({harnesses})} />
        <Label>可访问的文件</Label><Files machine={m} given={given} change={change} />
        <Gap /><Card><Row s wrap t="可查看额度" sub="不显示账户" right={<Toggle on={given.show_quota} label="可查看额度" onChange={show_quota => change({show_quota})} />} /></Card>
        <p className="words pt-3">使用你的账户和额度，可随时收回。部分订阅不允许多人共用，账户可能被限制。</p>
      </div>
    </Popup>
  );
}

/** Afterwards: the same settings on a page, each saved by itself. */
export function SharePage() {
  const {id = '', user = ''} = useParams(), s = useStore(), go = useNavigate(), m = s.machines[id], given = s.given[`${id} ${user}`], up = `/me/machines/${id}`, name = nameOf(s, user);
  if (!m || m.removed || !given || given.revoked) return <Page up={up}><Empty>已停止分享</Empty></Page>;
  const stop = async () => { if (await ask({title: `停止分享给${name}？`, body: `${name}在这台电脑上的 Bot 将停止工作，聊天和文件保留。`, yes: '收回'}) && await attempt(api('DELETE', `/machines/${id}/shares/${user}`), '已收回')) go(up, {replace: true}); };
  return (
    <Page title={`分享给${name}`} up={up}>
      <Who user={user} />
      <Label>设置</Label>
      <Card>
        <Row s chev t="可用的程序" right={programsOf(m, given)} onClick={() => openPopup(<Change kind="programs" machine={m} user={user} given={given} />)} />
        <Row s chev t="可访问的文件" right={levelText(given)} onClick={() => openPopup(<Change kind="files" machine={m} user={user} given={given} />)} />
        <Row s wrap t="可查看额度" sub="不显示账户" right={<Toggle on={given.show_quota} label="可查看额度" onChange={show_quota => attempt(put(m, user, {...given, show_quota}))} />} />
      </Card>
      <Gap /><Card><Row s danger t="收回分享" onClick={() => void stop()} /></Card>
      <p className="words pt-3">收回后，{name}在这台电脑上的 Bot 停止工作，聊天和文件保留。运行记录存在这台电脑上，{name}会知道你能看到。</p>
    </Page>
  );
}
function Change({kind, machine: m, user, given: before}: {kind: 'programs' | 'files'; machine: Machine; user: string; given: Given}) {
  const name = useStore(s => nameOf(s, user)), close = useClose(), [busy, run] = useBusy(), [given, setGiven] = useState(before), change = (what: Partial<Given>) => setGiven(old => ({...old, ...what}));
  const gone = before.harnesses.filter(id => !given.harnesses.includes(id));
  const save = () => void run(async () => { if ((given.level !== 'commands' || before.level === 'commands' || await sure(name)) && await attempt(put(m, user, tidy({...given, show_quota: before.show_quota})), '已保存')) close(); });
  return (
    <Popup title={kind === 'files' ? '可访问的文件' : '可用的程序'} action={<Btn kind="main" disabled={busy || !whole(given)} onClick={save}>保存</Btn>}>
      <div className="pb-2">
        {kind === 'files' ? <Files machine={m} given={given} change={change} /> : <Programs machine={m} given={given} change={harnesses => change({harnesses})} />}
        {kind === 'files' && gone.length ? <p className="words pt-3">{programsOf(m, {harnesses: gone})}不能限制可访问的文件，将不再分享。{given.harnesses.length ? '' : '请先添加其他程序。'}</p> : null}
      </div>
    </Popup>
  );
}

/** On the page of the computer: with whom, and what they may use. Never what they do with it. */
export function Shares({machine: m}: {machine: Machine}) {
  const s = useStore(), list = sharesOf(s, m.id);
  return (
    <><Label>分享给</Label>
      <Card inset={54}>
        {list.map(x => { const name = nameOf(s, x.user_id); return <Row s chev key={x.user_id} to={`/me/machines/${m.id}/share/${x.user_id}`} lead={<PersonFace name={name} avatar={s.people[x.user_id]?.avatar} size={32} />} t={name} sub={[programsOf(m, x), levelText(x)].join('，')} />; })}
        <Row s lead={<Sq icon={Plus} />} t="分享给好友" onClick={() => chooseFriend(m)} />
      </Card></>
  );
}
function chooseFriend(m: Machine) {
  if (!m.harnesses.some(h => !h.hidden)) { notify('这台电脑上没有可分享的程序'); return; }
  openPopup(<Friends machine={m} />);
}
function Friends({machine: m}: {machine: Machine}) {
  const friends = useFriends(), given = useStore(s => s.given), close = useClose(), left = friends.filter(f => given[`${m.id} ${f.id}`]?.revoked !== false);
  return <Popup title="分享给好友">{left.map(f => <Row key={f.id} chev lead={<PersonFace name={f.name} avatar={f.avatar} size={40} />} t={f.name} sub={f.username ? f.username : ''} onClick={() => { close(); openPopup(<ShareBox machine={m} user={f.id} />); }} />)}{left.length ? null : <Empty>{friends.length ? '已分享给所有好友' : '暂无好友'}</Empty>}</Popup>;
}
/** The other way round, from the page of a friend. */
export function shareWith(user: string, machines: Machine[]) {
  const box = (m: Machine) => { openPopup(<ShareBox machine={m} user={user} />); };
  if (machines.length === 1) box(machines[0]);
  else pickOne({title: '选择电脑', value: null as string | null, list: machines.map(m => ({value: m.id, name: m.name, sub: m.online ? '在线' : '离线'})), done: id => { box(machines.find(m => m.id === id)!); }});
}

/** What two friends share with each other, on the page of the other one. */
export function SharedBetween({user}: {user: string}) {
  const s = useStore(), machines = useMyMachines(), mine = machines.filter(m => sharesOf(s, m.id).some(x => x.user_id === user)), theirs = Object.values(s.shared).filter(m => m.owner_id === user && !m.revoked);
  return (
    <>
      {mine.length ? <><Label>分享给对方的电脑</Label><Card inset={54}>{mine.map(m => <Row s chev key={m.id} lead={<Sq icon={Monitor} />} t={m.name} sub={levelText(s.given[`${m.id} ${user}`])} to={`/me/machines/${m.id}/share/${user}`} />)}</Card></> : null}
      {theirs.length ? <><Label>对方分享给你的电脑</Label><Card inset={54}>{theirs.map(m => <Row s chev key={m.id} lead={<Sq icon={Monitor} />} t={m.name} sub={m.online ? '在线' : '离线'} to={`/me/machines/${m.id}`} />)}</Card></> : null}
    </>
  );
}
