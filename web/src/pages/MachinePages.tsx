import {useEffect, useState} from 'react';
import {Navigate, Route, Routes, useNavigate, useParams, useSearchParams} from 'react-router-dom';
import {ArrowUpRight, Ellipsis, Monitor, Plus, RefreshCw, Trash2} from 'lucide-react';
import {api, ApiError} from '@/api';
import {onWindows, useThisComputer} from '@/lib/client';
import {useIsDesktop} from '@/lib/media';
import {nameOf, stateOf, useMyBots, useMyMachines, useSharedMachines} from '@/sync/select';
import {useStore} from '@/sync/store';
import type {Bot, SharedMachine} from '@/protocol';
import {Face} from '@/ui/Face';
import {StarRing} from '@/ui/Mark';
import {Btn, Card, Empty, Gap, Hero, Ic, Label, Page, Row, Seg, Sq} from '@/ui/parts';
import {ask, attempt, Menu, notify, openPopup, Popup, useBusy} from '@/ui/popups';
import {AddProgram} from './AddProgram';
import MachineHarness from './MachineHarness';
import {newBot, stateText} from './BotForm';
import {Command, InstallButton, NO_MAC, PageAddress, SMART_SCREEN, SYSTEM, SYSTEMS, useOffers, type System} from './clients';
import {useOld, type Found} from './here';
import MachineImport from './MachineImport';
import {ChooseMemories, MemoriesDone, MemoriesLeft} from './MachineMemories';
import {MachineRows, Online, SharedRows} from './MachineList';
import {renameMachine} from './names';
import {scanPrograms} from './programs';
import {SharePage, Shares} from './share';
import {addedPath} from './start/guide';

export default function MachinePages() {
  return <Routes><Route index element={<List />} /><Route path="new" element={<Connect />} /><Route path=":id" element={<One />} /><Route path=":id/h/:harness" element={<MachineHarness />} /><Route path=":id/h/:harness/sessions" element={<MachineImport />} /><Route path=":id/h/:harness/memories" element={<ChooseMemories />} /><Route path=":id/h/:harness/memories/:done" element={<MemoriesDone />} /><Route path=":id/h/:harness/memories/:done/left" element={<MemoriesLeft />} /><Route path=":id/share/:user" element={<SharePage />} /><Route path="*" element={<Navigate to="/me/machines" replace />} /></Routes>;
}

/** A page on phones. On computers the list stands at the left, and the first one is open. */
function List() {
  const desktop = useIsDesktop(), list = useMyMachines(), shared = useSharedMachines(), here = useThisComputer(c => c.id), first = list.find(m => m.id === here) ?? list.find(m => m.online) ?? list[0] ?? shared[0];
  if (desktop) return <Navigate to={first ? `/me/machines/${first.id}` : '/me/machines/new'} replace />;
  return <Page title="电脑" up="/me"><MachineRows chev /><Row chev to="/me/machines/new" lead={<Sq icon={Plus} />} t={<span className="tint">添加电脑</span>} label="添加电脑" /><SharedRows chev /></Page>;
}

const PLATFORM = (p: string) => (/^win/i.test(p) ? 'Windows' : /^linux/i.test(p) ? 'Linux' : p);
const Big = () => <span className="sq size-20! rounded-3xl! [&_.i]:size-10!"><Monitor className="i" /></span>;
/** For those who have none yet: where their makers tell how to install them. */
const PROGRAMS = [['Claude Code', 'https://code.claude.com/docs/en/setup'], ['Codex', 'https://developers.openai.com/codex/cli'], ['Antigravity', 'https://antigravity.google/download']] as const;
const NODE = 'https://nodejs.org/en/download';
const Where = ({name, at}: {name: string; at: string}) => <a className="tap flex items-center gap-1 text-[14px] font-medium" href={at} target="_blank" rel="noopener noreferrer" aria-label={`${name}的安装说明`}>安装说明<ArrowUpRight className="i size-4!" /></a>;
const HowToGet = () => (
  <Popup title="安装 AI 程序" cancel="关闭" action={null}>
    <p className="words mb-3">装好任意一个，在电脑上打开并登录。</p>
    <Card>{PROGRAMS.map(([name, at]) => <Row s key={name} t={name} right={<Where name={name} at={at} />} />)}</Card>
    <p className="words mt-5 mb-3">Claude Code 和 Codex 还需要 Node.js。</p>
    <Card><Row s t="Node.js" right={<Where name="Node.js" at={NODE} />} /></Card>
  </Popup>
);
/** Where the client does not run, the computer shows a code; whoever has both in front of them says that they belong together. */
function Connect() {
  const go = useNavigate(), offers = useOffers().data?.clients, [query] = useSearchParams(), desktop = useIsDesktop(), [code, setCode] = useState(query.get('code') ?? ''), [found, setFound] = useState<Found | null>(null), [wrong, setWrong] = useState('');
  const [system, setSystem] = useState<System>(query.get('code') ? 'linux' : SYSTEM ?? 'windows'), [byCommand, setByCommand] = useState(false);
  const clean = code.toUpperCase().replace(/[^A-Z0-9]/g, '').slice(0, 8);
  useEffect(() => {
    setFound(null); setWrong('');
    if (clean.length < 8) return;
    let on = true;
    api<Found>('GET', `/pairings/${clean}`).then(f => { if (on) setFound(f); }, (error: ApiError) => { if (on) setWrong(error.message); });
    return () => { on = false; };
  }, [clean]);
  // A new one that comes in while this is open is the one that was waited for.
  const machines = useMyMachines(), [before] = useState(() => new Set(machines.map(m => m.id))), come = found ? undefined : machines.find(m => !before.has(m.id));
  useEffect(() => { if (come) go(addedPath(useStore.getState(), come.id), {replace: true}); }, [come?.id]);   // eslint-disable-line react-hooks/exhaustive-deps -- once, when it comes
  const coded = system === 'linux' || byCommand || !offers?.windows, here = system === SYSTEM, pack = system === 'linux' ? offers?.linux : offers;
  if (found) return <Confirm code={clean} found={found} no={() => { setCode(''); notify('已取消添加'); }} />;
  return (
    <Page title="添加电脑" up={desktop ? undefined : '/me/machines'}>
      <Seg className="mb-6 max-w-[460px]" value={system} list={SYSTEMS} onChange={setSystem} />
      {system === 'mac' || (offers && !pack) ? <div className="max-w-[460px]"><Empty>{system === 'mac' ? NO_MAC : '服务器暂未提供 Linux 版'}</Empty></div> : !offers ? null : (
        <ol className="howto way3 max-w-[460px]">
          <li><div><b>安装 AI 程序并登录</b><p className="dim">Claude Code、Codex 等，已有任意一个即可</p><Btn size="sm" className="mt-2" onClick={() => openPopup(<HowToGet />)}>安装方法</Btn></div></li>
          {coded ? (
            <>
              <li><div><b>{here ? '在终端运行命令' : system === 'linux' ? '在电脑上打开网址，复制命令到终端运行' : '在电脑的终端运行命令'}</b><div className="mt-2.5">{here || system === 'windows' ? <Command system={system} /> : <PageAddress />}</div></div></li>
              <li><div><b>输入终端里显示的配对码</b><input className="field mt-2.5 font-mono tracking-wider uppercase" value={code} onChange={e => setCode(e.target.value)} placeholder="XXXX XXXX" maxLength={12} autoComplete="off" autoCapitalize="characters" spellCheck={false} aria-label="配对码" aria-invalid={Boolean(wrong)} />{wrong ? <p className="bad mt-2 text-[13.5px]" role="alert">{wrong}</p> : null}</div></li>
            </>
          ) : (
            <>
              <li><div><b>{onWindows ? '下载并安装客户端' : '在电脑上打开网址，下载客户端'}</b><div className="mt-2.5">{onWindows ? <InstallButton kind="windows" /> : <PageAddress />}</div><p className="dim mt-2">{SMART_SCREEN}</p></div></li>
              <li><div><b>打开客户端，登录后点“添加”</b><p className="dim mt-1 flex items-center gap-2"><StarRing size={16} label="等待" />等待电脑连接，连上后自动继续</p></div></li>
            </>
          )}
        </ol>
      )}
      {system === 'windows' && offers?.windows ? <Btn kind="text" size="sm" onClick={() => setByCommand(!byCommand)}>{byCommand ? '改用客户端安装' : '改用命令安装'}</Btn> : null}
    </Page>
  );
}
function Confirm({code, found, no}: {code: string; found: Found; no: () => void}) {
  const {old, note} = useOld(found), [busy, run] = useBusy(), go = useNavigate();
  const connect = () => void run(async () => {
    let id = '';
    if (await attempt(api<{id: string}>('POST', `/pairings/${code}`, {name: found.name, machine_id: old?.id}).then(r => { id = r.id; }), '已添加')) go(addedPath(useStore.getState(), id), {replace: true});
  });
  return (
    <Page up="/me/machines">
      <Hero face={<Big />} title="添加这台电脑？" sub={[found.name, PLATFORM(found.platform), found.ip].filter(Boolean).join('，')} />
      <Label>核对电脑上显示的配对码</Label>
      <div className="box"><div className="bigcode py-1.5!">{code.slice(0, 4)} {code.slice(4)}</div></div>
      {old ? <><Gap /><Card><Row s t="关联已有电脑" sub={note} right={old.name} /></Card></> : null}
      <p className="words mt-3">不是你本人操作，请点“取消”。</p>
      <div className="pairbtn mt-6"><Btn onClick={no}>取消</Btn><Btn kind="main" disabled={busy} onClick={connect}>添加</Btn></div>
    </Page>
  );
}

function One() {
  const {id = ''} = useParams(), desktop = useIsDesktop(), here = useThisComputer(c => c.id === id), s = useStore(), go = useNavigate(), m = s.machines[id], bots = useMyBots().filter(b => b.machine_id === id), [busy, run] = useBusy(), shared = s.shared[id];
  if (!m && shared && !shared.revoked) return <Borrowed m={shared} bots={bots} />;
  if (!m || m.removed) return <Page up="/me/machines"><Empty>该电脑已删除</Empty></Page>;
  const path = `/machines/${id}`, scan = () => run(() => scanPrograms(id));
  const remove = async () => { if (await ask({title: `删除 ${m.name}？`, body: `电脑将断开连接，${bots.length ? `其中的 ${bots.length} 个 Bot 将不可用，` : ''}聊天记录和电脑上的文件保留。`, yes: '删除'}) && await attempt(api('DELETE', path), '已删除')) go('/me/machines', {replace: true}); };
  const more = <Menu trigger={<Ic icon={Ellipsis} label="更多" />} items={() => [{icon: RefreshCw, label: '重新检查程序', off: !m.online, on: () => void scan()}, {icon: Trash2, label: '删除电脑', danger: true, on: () => void remove()}]} />;
  const updateText = m.update?.state === 'fetching' ? '正在下载电脑程序更新' : m.update?.state === 'waiting' ? '当前任务完成后自动更新' : m.update?.state === 'failed' ? '更新失败' : '';
  const updateSelf = () => run(async () => {
    try {
      const r = await api<{started: boolean}>('POST', `${path}/update`, {});
      notify(r.started ? '已开始更新电脑程序' : '已是最新版本', {tone: r.started ? 'good' : undefined});
    } catch (error) {
      notify(error instanceof ApiError ? error.message : '更新失败，请重试', {tone: 'danger'});
    }
  });
  const canUpdate = m.online && Boolean(m.update_available) && m.update?.state !== 'fetching' && m.update?.state !== 'waiting';
  return (
    <Page title={m.name} onTitle={() => renameMachine(m)} up={desktop ? undefined : '/me/machines'} right={more}>
      <p className="words"><Online m={m} />{`${here ? '，这台电脑' : ''}，${PLATFORM(m.platform)}${m.version ? `，电脑程序 ${m.version}` : ''}`}</p>
      {(m.update || (m.online && m.update_available)) ? (
        <><Label>电脑程序</Label><Card>
          <Row s wrap t={m.update_available ? '有新版本' : '更新状态'} sub={updateText ? <span className={m.update?.state === 'failed' ? 'bad' : 'tint'}>{updateText}{m.update?.note ? `：${m.update.note}` : ''}</span> : undefined}
            right={m.update?.state === 'fetching' || m.update?.state === 'waiting'
              ? <span className="inline-flex items-center gap-1.5 text-[13px] tint"><StarRing size={16} label="更新中" />{m.update.state === 'fetching' ? '下载中' : '等待更新'}</span>
              : canUpdate ? <Btn size="sm" kind="main" disabled={busy} onClick={() => void updateSelf()}>更新电脑程序</Btn> : undefined} />
        </Card></>
      ) : null}
      <Label>已安装的程序</Label>
      <Card>
        {m.harnesses.map(h => {
          const tags = [
            h.updating && h.hidden ? '已隐藏' : '',
            (h.programs?.length ?? 0) > 1 ? `${h.programs!.length} 个副本` : '',
            (h.accounts ?? []).some(a => a.state === 'signed_out' || Boolean(a.link)) ? '账户异常' : '',
          ].filter(Boolean);
          const detail = [h.updating ? (h.update_note || '正在更新…') : h.state === 'ready' ? h.version : h.note, ...tags].filter(Boolean).join('，');
          const status = h.updating ? <span className="inline-flex items-center gap-1.5 tint"><StarRing size={15} label="更新中" />更新中</span> : h.hidden ? '已隐藏' : h.state === 'ready' ? <span className="good">可用</span> : h.state === 'checking' ? <span className="inline-flex items-center gap-1.5 dim"><StarRing size={15} label="正在检查" />正在检查</span> : <span className="warn">{stateText(h)}</span>;
          const n = bots.filter(b => b.harness === h.id).length, make = m.online && !n && !h.hidden && h.state === 'ready';
          return <Row s wrap chev key={h.id} to={`/me/machines/${m.id}/h/${encodeURIComponent(h.id)}`} t={h.name} sub={[n ? `${n} 个 Bot` : '', h.remembered && h.state === 'ready' ? '可导入历史数据' : detail].filter(Boolean).join('，') || undefined} right={make ? <Btn size="sm" onClick={() => newBot(go, m, h)}>新建 Bot</Btn> : status} />;
        })}
        {m.harnesses.length ? null : (m.online || m.version ? <Row s wrap t="未找到可用程序" sub="安装并登录后，请点右上角“重新检查程序”" /> : bots.length ? <Row s wrap chev to="/me/machines/new" t="等待重新添加" sub="在这台电脑上安装客户端并登录，添加后沿用原有 Bot" /> : <Row s wrap t="等待连接" sub="电脑上的程序启动后自动连接" />)}
        {m.online ? <Row s lead={<Sq icon={Plus} />} t="添加程序" onClick={() => openPopup(<AddProgram machine={m.id} />)} /> : null}
      </Card>
      <BotsThere bots={bots} />
      <Shares machine={m} />
    </Page>
  );
}

function BotsThere({bots}: {bots: Bot[]}) {
  const s = useStore(), [all, setAll] = useState(false);
  if (!bots.length) return null;
  return <><Label>Bot</Label><Card inset={54}>{(all || bots.length <= 6 ? bots : bots.slice(0, 5)).map(b => { const state = stateOf(s, b); return <Row s chev key={b.id} to={`/bot/${b.id}`} lead={<Face id={b.id} size={32} />} t={nameOf(s, b.id)} right={<span className={state.tone}>{state.text}</span>} />; })}{!all && bots.length > 6 ? <Row s chev lead={<Sq icon={Ellipsis} />} t={`全部 ${bots.length} 个`} onClick={() => setAll(true)} /> : null}</Card></>;
}
/** The computer of a friend: what I may use there, and my own Bots on it. */
function Borrowed({m, bots}: {m: SharedMachine; bots: Bot[]}) {
  const go = useNavigate(), desktop = useIsDesktop(), name = useStore(s => nameOf(s, m.owner_id));
  return (
    <Page title={m.name} up={desktop ? undefined : '/me/machines'}>
      <p className="words"><Online m={m} />，{name}分享的，{PLATFORM(m.platform)}</p>
      <Label>可用的程序</Label>
      <Card>{m.harnesses.map(h => <Row s wrap key={h.id} t={h.name} sub={h.state === 'ready' ? undefined : <span className="warn">{stateText(h)}</span>} right={<Btn size="sm" onClick={() => newBot(go, m, h)}>新建 Bot</Btn>} />)}{m.harnesses.length ? null : <Row s t={<span className="dim">暂无可用程序</span>} />}</Card>
      <BotsThere bots={bots} />
      <p className="words pt-3">使用{name}的额度，对方能看到运行记录。</p>
    </Page>
  );
}
