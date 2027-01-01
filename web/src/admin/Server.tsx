import {useState} from 'react';
import {Copy} from 'lucide-react';
import {copy} from '@/lib/clipboard';
import {fileSize, moment} from '@/lib/time';
import {OnPhone, Reach, useKept, type Job, type Kept} from '@/pages/kept';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Empty, Gap, Row, Toggle} from '@/ui/parts';
import {ask, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {Head} from './parts';

type Change = ReturnType<typeof useKept>['change'];
const DOING: Record<Job, string> = {backup: '正在备份', restore: '正在恢复', update: '正在升级', sign_in: '正在登录 Tailscale', open: '正在开通网址'};

/** Only where a program looks after this server: on somebody's own computer. */
export function Server() {
  const {kept, error, reload, change} = useKept();
  if (!kept) return <><Head title="服务器" />{kept === null ? <Empty>这台服务器不由繁星管理</Empty> : <Pending of={{error, reload}} />}</>;
  const {backup, newer, busy} = kept, why = (job: Job) => (kept.failed?.what === job ? <span className="bad">{kept.failed.why}</span> : undefined);
  const upgrade = async () => { if (newer && await ask({title: `升级到 ${newer}？`, body: '升级前自动备份。升级期间所有人暂时无法使用。', yes: '升级', danger: false})) await change({what: 'update'}); };
  return (
    <>
      <Head title="服务器"><span className="dim text-[14px]"><span className="good">运行中</span>，{kept.name}</span></Head>
      {busy ? <p className="dim text-[14px]" role="status">{DOING[busy]}</p> : null}
      <div className="w-full max-w-[620px]">
        <Card>
          {kept.address
            ? <Row s t="网址" sub={kept.address} right={<Btn size="sm" icon={Copy} onClick={() => void copy(kept.address!)}>复制</Btn>} />
            : <Row s chev t="网址" sub="目前只能在这台电脑上使用" right="开通" onClick={() => openPopup(<ReachBox />)} />}
          {kept.address ? <Row s chev t="添加手机" onClick={() => openPopup(<Popup title="在手机上打开" width={440}><div className="pb-3"><OnPhone address={kept.address!} /></div></Popup>)} /> : null}
        </Card>
        <Gap />
        <Card>
          <Row s t="开机自动启动" right={<Toggle on={kept.autostart} label="开机自动启动" onChange={on => change({what: 'autostart', on})} />} />
          <Row s t="防止电脑睡眠" sub="睡眠后所有人都连不上" right={<Toggle on={kept.awake} label="防止电脑睡眠" onChange={on => change({what: 'awake', on})} />} />
        </Card>
        <Gap />
        <Card>
          <Row s wrap={Boolean(backup.failed)} t="每天备份" sub={backup.failed ? <span className="bad">上次备份失败：{backup.failed}</span> : backup.last ? `上次：${moment(backup.last)}` : '还没有备份'} right={<Toggle on={backup.on} label="每天备份" onChange={on => change({what: 'backup', on})} />} />
          <Row s chev t="备份位置" right={backup.folder} onClick={() => openPopup(<Folder now={backup.folder} change={change} />)} />
          <Row s chev t="从备份恢复" sub={why('restore')} onClick={() => openPopup(<Backups change={change} />)} />
        </Card>
        <Gap />
        <Card><Row s chev={Boolean(newer)} t="版本" sub={why('update')} right={newer ? `${newer} 可用` : `${kept.version}${kept.checked ? '，已是最新' : ''}`} onClick={newer && !busy ? () => void upgrade() : undefined} /></Card>
      </div>
    </>
  );
}
function ReachBox() {
  const {kept, change} = useKept(true), done = kept?.address && !kept.busy;
  return <Popup title={done ? '在手机上打开' : '让手机也能连上'} width={440}><div className="pb-3">{!kept ? null : done ? <OnPhone address={kept.address!} /> : <Reach kept={kept} change={change} />}</div></Popup>;
}
function Folder({now, change}: {now: string; change: Change}) {
  const [text, setText] = useState(now), close = useClose(), [busy, run] = useBusy();
  const save = () => void run(async () => { if (await change({what: 'folder', folder: text.trim()}, '已保存')) close(); });
  return (
    <Popup title="备份位置" action={<Btn kind="main" disabled={busy || !text.trim() || text.trim() === now} onClick={save}>保存</Btn>}>
      <div className="flex flex-col gap-3 pb-3">
        <input className="field" value={text} onChange={e => setText(e.target.value)} aria-label="文件夹" placeholder="D:\繁星备份" spellCheck={false} />
        <p className="words">备份包含所有人的聊天、文件和密钥，请放在只有你能打开的地方。以前的备份留在原位置。</p>
      </div>
    </Popup>
  );
}
function Backups({change}: {change: Change}) {
  const {kept} = useKept(true), close = useClose(), list: Kept['backup']['list'] = kept?.backup.list ?? [], busy = Boolean(kept?.busy);
  const restore = async (name: string, at: number) => {
    if (await ask({title: `恢复到${moment(at)}？`, body: '之后的消息和设置会被替换，所有人暂时无法使用。恢复前会自动备份当前数据。', yes: '恢复'}) && await change({what: 'restore', name})) close();
  };
  return (
    <Popup title="从备份恢复" action={<Btn disabled={busy} onClick={() => void change({what: 'back_up'})}>{kept?.busy === 'backup' ? '正在备份' : '立即备份'}</Btn>}>
      <div className="pb-3">{list.length ? <Card>{list.map(b => <Row s chev key={b.name} t={moment(b.at)} right={fileSize(b.size)} onClick={busy ? undefined : () => void restore(b.name, b.at)} />)}</Card> : <Empty>还没有备份</Empty>}</div>
    </Popup>
  );
}
