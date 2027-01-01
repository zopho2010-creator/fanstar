import {useEffect} from 'react';
import {useNavigate, useParams, useSearchParams} from 'react-router-dom';
import {ChevronLeft, ChevronRight, Download, FileCode} from 'lucide-react';
import {api, ApiError} from '@/api';
import {useLoad} from '@/lib/load';
import {useIsDesktop} from '@/lib/media';
import type {Branch, Diff} from '@/protocol';
import type {Maker} from '@/panel/tree';
import {chatName, fileName, folderOf, nameOf, runOf} from '@/sync/select';
import {setDraft, useStore, type Chat} from '@/sync/store';
import {Face} from '@/ui/Face';
import {Loading} from '@/ui/Mark';
import {BackButton, Btn, Card, Empty, Ic, Row, Sq} from '@/ui/parts';
import {ask, notify, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {useChanges, type Changed} from './changes';
import {DiffView} from './DiffView';
import {openMachineFile} from './files';

interface Status { git: boolean; on?: string; files: Changed[]; total?: number; branch?: (Branch & {of?: Maker}) | null }
export const Count = ({file}: {file: Changed}) => <>{file.added ? <span className="good">+{file.added}</span> : null}{file.removed ? <span className="bad">−{file.removed}</span> : null}</>;

/**
 * What a Bot changed: with `run` in the address what one reply did, else everything in its folder that is not committed or merged.
 * Two columns on computers, one after the other on phones.
 */
export default function ChangesPage() {
  const {id = '', bot = ''} = useParams(), [query] = useSearchParams(), run = query.get('run'), branch = query.get('branch'), inside = query.get('inside'), chat = useStore(s => s.chats[id]);
  if (!chat?.bots[bot]) return <><header className="back"><BackButton up={`/chat/${id}`} /></header><Empty>未找到该 Bot</Empty></>;
  return run ? <OfRun key={run} chat={chat} bot={bot} run={run} /> : <OfFolder key={`${bot}/${inside ?? ''}/${branch ?? ''}`} chat={chat} bot={bot} name={branch} inside={inside} />;
}

function OfRun({chat, bot, run}: {chat: Chat; bot: string; run: string}) {
  const {files, diffs, loading, wrong} = useChanges(run, chat.parts[run]);
  return <Files chat={chat} bot={bot} files={files} loading={loading && !wrong} note="本次回复的改动" empty={wrong || '本次未修改文件'} show={path => (diffs.has(path) ? <>{diffs.get(path)!.map((d, k) => <DiffView key={k} diff={d} />)}</> : <NoDiff />)} />;
}
const NoDiff = () => <Empty>该文件的改动未记录</Empty>;

/** `name`: another branch of the repository than the one it works in here. `inside`: a repository in its folder, only to be looked at. */
function OfFolder({chat, bot, name, inside}: {chat: Chat; bot: string; name: string | null; inside: string | null}) {
  const aside = {...(name ? {branch: name} : {}), ...(inside ? {inside} : {})}, asked = new URLSearchParams(aside).toString();
  const base = `/chats/${chat.id}/bots/${bot}`, {data, error, loading, reload} = useLoad<Status>(`${base}/changes${asked && `?${asked}`}`), own = useStore(s => chat.bots[bot].owner_id === s.me?.id), [busy, start] = useBusy();
  const working = Boolean(runOf(chat, bot)), files = data?.files ?? [], branch = data?.branch, waits = branch && (branch.ahead > 0 || branch.files > 0 || branch.unsaved);
  // Once it is done working, what it left is read again.
  useEffect(() => { if (!working) void reload(); }, [working, reload]);
  const finish = (what: 'merge' | 'discard') => start(async () => {
    if (what === 'discard' && !await ask({title: '放弃这些改动？', body: `${files.length} 个文件将还原为主目录中的版本，不能恢复。`, yes: '放弃'})) return;
    if (!branch?.head) { notify('分支信息尚未就绪，请稍后重试', {tone: 'danger'}); return; }
    try { await api('POST', `${base}/${what}`, {head: branch.head, ...(name ? {branch: name} : {})}); notify(what === 'merge' ? '已合并到主目录' : '已放弃', {tone: 'good'}); }
    catch (e) {
      const code = e instanceof ApiError ? e.code : '';
      if (code === 'conflict') openPopup(<Conflict chat={chat} bot={bot} name={name} />);
      else if (code === 'main_dirty') await ask({title: '主目录有未提交的改动', body: '请先提交或暂存，再进行合并。', yes: '知道了', danger: false});
      else if (code === 'branch_unsaved') await ask({title: '分支里有未提交的改动', body: '请先让 Bot 提交，再进行合并。', yes: '知道了', danger: false});
      else notify((e as Error).message, {tone: 'danger'});
    }
    await reload();
  });
  const note = !data ? '' : !data.git ? '' : [inside ? fileName(inside) : name ?? '', `${data.total ?? files.length} 个文件`, branch ? (branch.unsaved ? '有未提交的改动' : waits ? '未合并' : '已全部合并') : data.on ? `位于 ${data.on}，未提交` : ''].filter(Boolean).join('，');
  return (
    <Files chat={chat} bot={bot} aside={asked} title={inside ? name ?? fileName(inside) : undefined} files={files} loading={loading && !error} note={note} empty={error ? error.message : data?.git === false ? '工作目录不是 Git 仓库，无法显示全部改动。可在每条回复的工作内容里查看单次改动。' : '无改动'}
      actions={own && waits && !inside ? <>{name && !branch.of ? null : <Btn kind="no" disabled={busy || working} onClick={() => void finish('discard')}>放弃</Btn>}<Btn kind="main" disabled={busy || working} onClick={() => void finish('merge')}>合并</Btn></> : null} show={path => <Fetched path={`${base}/diff?${new URLSearchParams({path, ...aside})}`} />} />
  );
}
function Fetched({path}: {path: string}) {
  const {data, error} = useLoad<Diff & {binary?: boolean}>(path);
  return error ? <Empty>{error.message}</Empty> : !data ? <Loading compact text="正在读取改动…" /> : data.binary ? <Empty>非文本文件，无法显示改动</Empty> : <DiffView diff={data} />;
}

/** The main folder is as it was. Someone who knows both sides is asked to bring them together. */
function Conflict({chat, bot, name}: {chat: Chat; bot: string; name: string | null}) {
  const s = useStore(), go = useNavigate(), close = useClose(), lead = chat.group?.coordinator_id;
  const ask = (who: string) => {
    const call = chat.kind === 'group' ? `@${nameOf(s, who, chat)} ` : '';
    setDraft(chat.id, {text: name ? `${call}分支 ${name} 和主目录有冲突，请把主目录的最新提交合并进这个分支，解决冲突后告诉我。` : `${call}${who === bot ? '你' : nameOf(s, bot, chat)}的分支和主目录有冲突，请把主目录的最新提交合并进${who === bot ? '你' : '它'}的分支，解决冲突后告诉我。`});
    close(); go(`/chat/${chat.id}`);
  };
  return (
    <Popup title="合并有冲突" cancel="稍后处理" action={null}>
      <p className="words pb-4">部分内容在两边均有修改。尚未合并，主目录未变更。</p>
      <Card inset={54}>
        <Row s chev lead={<Face id={bot} chat={chat} size={32} still />} t={`由${nameOf(s, bot, chat)}解决`} sub="由改动者处理冲突" onClick={() => ask(bot)} />
        {lead && lead !== bot ? <Row s chev lead={<Face id={lead} chat={chat} size={32} still />} t="由负责人解决" onClick={() => ask(lead)} /> : null}
      </Card>
    </Popup>
  );
}

/** `aside`: what else the address says, when it is not the work of this chat. */
function Files({chat, bot, aside, title, files, loading, note, empty, actions, show}: {chat: Chat; bot: string; aside?: string; title?: string; files: Changed[]; loading?: boolean; note: string; empty: string; actions?: React.ReactNode; show: (path: string) => React.ReactNode}) {
  const desktop = useIsDesktop(), [query, setQuery] = useSearchParams(), s = useStore(), wanted = query.get('path'), at = Math.max(files.findIndex(f => f.path === wanted), desktop ? 0 : -1), file = files[at];
  const open = (k: number, replace = true) => setQuery(old => { old.set('path', files[k].path); return old; }, {replace});
  const rows = files.map((f, k) => <Row s key={f.path} on={desktop && k === at} lead={desktop ? undefined : <Sq icon={FileCode} />} t={fileName(f.path)} sub={folderOf(f.path)} right={<Count file={f} />} onClick={() => open(k, desktop)} />);
  const name = nameOf(s, bot, chat), download = file && !aside ? <Ic icon={Download} label="下载文件" onClick={() => void openMachineFile(chat.id, bot, file.path, {only: true})} /> : null;
  if (desktop) return (
    <>
      <header className="hd pl-3!"><BackButton up={`/chat/${chat.id}`} /><Face id={bot} chat={chat} size={36} /><span className="rm"><span className="t">{title ?? `${name}的改动`}</span><span className="sub">{[chat.kind === 'group' ? chatName(s, chat) : '', note].filter(Boolean).join('，')}</span></span>{actions}</header>
      {files.length ? (
        <div className="flex min-h-0 flex-1">
          <div className="scrolls w-[270px] flex-none pt-1 pr-2 pb-4 pl-4">{rows}</div>
          <div className="mt-1 mr-5 mb-5 ml-2 flex min-w-0 flex-1 flex-col overflow-hidden rounded-2xl" style={{background: 'var(--code)'}}>
            <div className="flex flex-none items-center gap-3 border-b border-line py-1.5 pr-2 pl-4 font-medium"><span className="cut flex-1">{file?.path}</span>{file ? <span className="right"><Count file={file} /></span> : null}{download}</div>
            <div className="scrolls min-h-0 flex-1 py-1.5" key={file?.path}>{file ? show(file.path) : null}</div>
          </div>
        </div>
      ) : <div className="page">{loading ? <Loading text="正在读取改动…" /> : <Empty>{empty}</Empty>}</div>}
    </>
  );
  if (file) return (
    <>
      <header className="back"><BackButton up={`/chat/${chat.id}/changes/${bot}${aside ? `?${aside}` : ''}`} /><span className="t cut">{fileName(file.path)}</span><span className="right"><Count file={file} /></span>{download}</header>
      <div className="scrolls min-h-0 flex-1" key={file.path}>{show(file.path)}</div>
      <div className="flex flex-none items-center justify-between border-t border-line px-4 pt-2 pb-[max(12px,env(safe-area-inset-bottom))]">
        <Ic icon={ChevronLeft} label="上一个" disabled={at === 0} onClick={() => open(at - 1)} /><span className="dim small">第 {at + 1} 个，共 {files.length} 个</span><Ic icon={ChevronRight} label="下一个" disabled={at === files.length - 1} onClick={() => open(at + 1)} />
      </div>
    </>
  );
  return (
    <>
      <header className="back"><BackButton up={`/chat/${chat.id}`} /><span className="t">文件</span></header>
      <div className="page scrolls"><div>
        <Row lead={<Face id={bot} chat={chat} size={40} />} t={title ?? name} sub={note} />
        {files.length ? <Card inset={54}>{rows}</Card> : loading ? <Loading text="正在读取改动…" /> : <Empty>{empty}</Empty>}
        {actions ? <div className="pairbtn mt-3">{actions}</div> : null}
      </div></div>
    </>
  );
}
