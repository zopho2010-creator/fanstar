import {useState} from 'react';
import {useNavigate} from 'react-router-dom';
import {FileText, Folder, FolderOpen} from 'lucide-react';
import {api} from '@/api';
import {useLoad} from '@/lib/load';
import {moment} from '@/lib/time';
import {pickDirectory} from '@/pages/Directory';
import {openMachineFile} from '@/chat/files';
import {fileName} from '@/sync/select';
import {useStore} from '@/sync/store';
import {COLORS} from '@/ui/Face';
import {Loading} from '@/ui/Mark';
import {Btn, Row} from '@/ui/parts';
import {ask, attempt, openPopup, Popup, useClose} from '@/ui/popups';
import {hereOf, layout, stateOfBranch, type Known, type Lane, type Plain, type Tree} from './tree';

// Where a topic works: the branches of the repository, or what lies in the folder when it has no Git.

export const openFolder = (chat: string, bot: string) => { openPopup(<FolderBox chat={chat} bot={bot} />); };
/** The folder chosen for this topic, else that of the Bot. */
export const folderText = (path: string | null | undefined) => (path ? fileName(path) || path : '独立文件夹');

function FolderBox({chat: id, bot}: {chat: string; bot: string}) {
  const mine = useStore(s => s.bots[bot]), slot = useStore(s => s.chats[id]?.slots[bot]), usual = mine?.directory ?? null, path = slot?.directory ?? usual;
  // `inside`: which folder in it is looked at, from there on; empty for the one the topic works in.
  const [inside, setInside] = useState(''), aside = inside ? {inside} : undefined;
  const {data, error, reload} = useLoad<Tree | Plain>(`/chats/${id}/bots/${bot}/tree${aside ? `?${new URLSearchParams(aside)}` : ''}`), [rest, setRest] = useState<'open' | 'merged' | null>(null), go = useNavigate(), close = useClose();
  const show = (name: string) => { close(); go(`/chat/${id}/changes/${bot}${data?.git && data.own === name ? '' : `?${new URLSearchParams({branch: name, ...aside})}`}`); };
  const open = (name: string, folder: boolean) => { const to = inside ? `${inside}/${name}` : name; if (folder) setInside(to); else void openMachineFile(id, bot, to); };
  const change = () => pickDirectory({machine: mine?.machine_id ?? '', value: slot?.directory ?? null, none: '使用默认目录', done: async to => {
    const directory = to === usual ? null : to;
    if (directory === (slot?.directory ?? null)) return;
    if (slot?.fresh === false && !await ask({title: '更换目录？', body: '将开始新的上下文，并带上之前的内容。聊天记录不变。', yes: '更换', danger: false})) return;
    if (await attempt(api('PATCH', `/chats/${id}/bots/${bot}`, {directory}))) void reload();
  }});
  if (rest && data?.git) return <Popup title={rest === 'merged' ? '已合并的分支' : '更早的分支'} back={() => setRest(null)}><Names list={data[rest]} show={show} /></Popup>;
  const list = !data ? (error ? <p className="words py-6 text-center">{error.message}</p> : <Loading compact text="正在读取目录…" />) : data.git ? <Branches tree={data} aside={Boolean(inside)} chat={id} bot={bot} show={show} onRest={setRest} /> : <Files plain={data} name={inside ? fileName(inside) : folderText(path)} open={open} />;
  if (inside) return (
    <Popup title={fileName(inside)} back={() => setInside(inside.split('/').slice(0, -1).join('/'))}>
      <p className="words px-2.5 pb-3"><span className="block break-all">{data?.folder ?? inside}</span>{data?.git ? '本话题不在这个仓库里工作，这里只能查看。' : null}</p>
      {list}
    </Popup>
  );
  return (
    <Popup title={folderText(path)} cancel="关闭" action={<Btn onClick={change}>更换目录</Btn>}>
      <p className="words px-2.5 pb-3">{path ? <span className="block break-all">{path}</span> : null}{!data ? null : !data.git ? (path ? '不是 Git 仓库，直接在目录里修改。' : '该 Bot 自己的文件夹。') : data.own ? '每个话题在自己的分支里修改，合并后才进入主目录。' : '本话题在主目录里工作，也可以新建分支。'}</p>
      {list}
    </Popup>
  );
}

const H = 56, SIDE = 16, mid = (row: number) => row * H + H / 2;
/** `aside`: of a repository this topic does not work in. */
function Branches({tree, aside, chat, bot, show, onRest}: {tree: Tree; aside: boolean; chat: string; bot: string; show: (name: string) => void; onRest: (which: 'open' | 'merged') => void}) {
  const color = useStore(s => COLORS[(s.bots[bot]?.color ?? 0) % COLORS.length]), {rows, lines, lanes, main} = layout(tree), here = aside ? null : hereOf(tree, chat, bot);
  const mine = (b: Known) => b.of?.chat_id === chat && b.of.bot_id === bot, apart = Math.min(20, 64 / Math.max(1, lanes)), gutter = SIDE + lanes * apart + 14;
  const lead = <span className="flex-none" style={{width: gutter - 10}} />, inFolder = !aside && !here && !tree.own;
  return (
    <>
      <div className="relative">
        {rows.map(row => {
          if (row.kind === 'commit') return <Row s key={row.commit.id} className="h-14" lead={lead} t={row.commit.title} sub={`主目录的提交，${moment(row.commit.at * 1000)}`} />;
          if (row.kind === 'main') return <Row s key="main" on={inFolder} className="h-14" lead={lead} t="主目录" sub={[tree.main.on, inFolder ? '本话题在这里' : tree.main.at ? moment(tree.main.at * 1000) : '', tree.main.at ? '' : '暂无提交', tree.main.unsaved ? `${tree.main.unsaved} 个文件未提交` : ''].filter(Boolean).join('，')} />;
          const b = row.branch;
          return <Row s chev key={b.name} on={here === b.name} className="h-14" lead={lead} t={titleOf(b)} sub={[whose(b, mine(b)), stateOfBranch(b)].filter(Boolean).join('，')} onClick={() => show(b.name)} />;
        })}
        <svg className="pointer-events-none absolute top-0 left-0" width={gutter} height={rows.length * H} aria-hidden="true" fill="none" strokeWidth="2.2" strokeLinecap="round">
          <path d={`M${SIDE} ${mid(main)}V${tree.commits.length > 1 || lines.some(l => l.from > main) ? rows.length * H : mid(main)}`} stroke="var(--ink)" />
          {lines.map(line => <path key={line.branch.name} d={course(line, SIDE + (line.lane + 1) * apart)} stroke={mine(line.branch) ? color : 'var(--ink3)'} />)}
          {rows.map((row, k) => (row.kind === 'branch' ? null : <circle key={k} cx={SIDE} cy={mid(k)} r="5" fill="var(--ink)" />))}
          {lines.map(({branch, row, lane}) => { const own = mine(branch) ? color : 'var(--ink3)'; return <circle key={branch.name} cx={SIDE + (lane + 1) * apart} cy={mid(row)} r="5" fill={branch.merged ? 'var(--raised)' : own} stroke={own} />; })}
        </svg>
      </div>
      {tree.open.length ? <Row s chev t="更早的分支" right={`${tree.open.length} 个未合并`} onClick={() => onRest('open')} /> : null}
      {tree.merged.length ? <Row s chev t="已合并的分支" right={`${tree.merged.length} 个`} onClick={() => onRest('merged')} /> : null}
    </>
  );
}
const titleOf = (b: Known) => (b.of && !b.of.made ? b.of.title : b.name);
const whose = (b: Known, mine: boolean) => (!b.of ? '' : mine ? (b.of.made ? '本话题新建' : '本话题') : b.of.made ? `“${b.of.title}”新建` : '其他话题');

/** From the main line up beside it, and back into it if it was merged. */
function course({row, from, into}: Lane, x: number) {
  const bend = (a: number, low: number, b: number) => `C${a} ${low - 22} ${b} ${low - 12} ${b} ${low - 38}`;
  const begin = `M${SIDE} ${mid(from)}${bend(SIDE, mid(from), x)}`;
  return into === null ? `${begin}V${mid(row)}` : `${begin}V${mid(into) + 38}${bend(x, mid(into) + 38, SIDE)}`;
}

const Names = ({list, show}: {list: Known[]; show: (name: string) => void}) => <div className="pb-2">{list.map(b => <Row s chev key={b.name} t={titleOf(b)} sub={[b.of ? whose(b, false) : '', moment(b.at * 1000)].filter(Boolean).join('，')} onClick={() => show(b.name)} />)}</div>;

function Files({plain, name, open}: {plain: Plain; name: string; open: (name: string, folder: boolean) => void}) {
  const icon = (Icon: typeof Folder) => <Icon className="i dim" />;
  return (
    <div className="pb-2">
      <Row s lead={icon(FolderOpen)} t={name} />
      <div className="kids">{plain.entries.map(e => <Row s chev key={e.name} lead={icon(e.folder ? Folder : FileText)} t={e.name} right={e.git ? 'Git 仓库' : undefined} onClick={() => open(e.name, e.folder)} />)}</div>
      {plain.entries.length ? null : <p className="words px-2.5 py-2">暂无文件</p>}
      {plain.more ? <p className="words px-2.5 py-2">还有 {plain.more} 个未列出</p> : null}
    </div>
  );
}
