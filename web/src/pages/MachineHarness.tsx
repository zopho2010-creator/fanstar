import {QuotaList, useQuotaNow} from '@/ui/Meter';
import {StarRing} from '@/ui/Mark';
import {useState} from 'react';
import {useNavigate, useParams} from 'react-router-dom';
import {Brain, Download, ExternalLink, History, LogIn, Plus, RefreshCw, Trash2} from 'lucide-react';
import {api, ApiError} from '@/api';
import {moment} from '@/lib/time';
import type {Account, Harness} from '@/protocol';
import {fileName, useMyBots} from '@/sync/select';
import {useStore} from '@/sync/store';
import {Btn, Card, Chosen, Empty, Gap, Label, Page, Row, Sq, Toggle} from '@/ui/parts';
import {ask, attempt, notify, openPopup, Popup, progress, useBusy, useClose} from '@/ui/popups';
import {OwnRows, removeProgram} from './AddProgram';
import {accountName, accountStateText, stateText} from './BotForm';
import {safeHref, signIn} from './programs';

export default function MachineHarness() {
  const {id = '', harness: harnessId = ''} = useParams();
  const s = useStore(), m = s.machines[id], h = m?.harnesses.find(x => x.id === harnessId);
  const go = useNavigate(), myBots = useMyBots(), [busy, run] = useBusy();
  if (!m || m.removed) return <Page up="/me/machines"><Empty>该电脑已删除</Empty></Page>;
  if (!h) return <Page up={`/me/machines/${id}`}><Empty>这台电脑上未安装该程序</Empty></Page>;

  const path = `/machines/${id}`, here = `/me/machines/${id}/h/${encodeURIComponent(h.id)}`;
  const askOp = (op: string, args: object) => api('POST', `${path}/ask`, {op, args});
  const toggleHidden = (hidden: boolean) => run(() => attempt(askOp('harness.set', {harness: h.id, hidden}), hidden ? '已隐藏' : '已恢复'));
  const pickProgram = (program: string) => void run(() => attempt(askOp('harness.set', {harness: h.id, program}), '已切换程序副本'));
  const updateHarness = () => void run(() => attempt(askOp('harness.update', {harness: h.id}), '已开始更新'));
  const refreshAccount = (account: string) => void run(async () => {
    const notice = progress('正在读取账户和额度…');
    try { await attempt(askOp('account.read', {harness: h.id, ...(account ? {account} : {})}), '已刷新'); }
    finally { notice.close(); }
  });
  const startLogin = (account?: string) => void run(() => signIn(id, h.id, account));
  const remove = () => void run(async () => { if (await removeProgram(id, h, myBots.filter(b => b.machine_id === id && b.harness === h.id).length)) go(`/me/machines/${id}`, {replace: true}); });
  const removeAccount = (a: Account) => {
    const others = (h.accounts ?? []).filter(x => x.id !== a.id);
    const usedBy = myBots.filter(b => b.machine_id === id && b.harness === h.id && (b.account ?? '') === a.id);
    if (usedBy.length) {
      openPopup(<MoveAndRemove machineId={id} harness={h} account={a} others={others} count={usedBy.length} />);
      return;
    }
    void run(async () => {
      if (!await ask({title: `移除 ${accountName(a)}？`, body: '将退出并删除该独立登录，电脑上的默认登录不受影响。', yes: '移除'})) return;
      try {
        await api('DELETE', `${path}/harnesses/${encodeURIComponent(h.id)}/accounts/${encodeURIComponent(a.id)}`);
        notify('已移除', {tone: 'good'});
      } catch (error) {
        if (error instanceof ApiError && error.code === 'account_used') {
          openPopup(<MoveAndRemove machineId={id} harness={h} account={a} others={others} count={0} message={error.message} />);
        } else {
          notify(error instanceof ApiError ? error.message : '操作失败，请重试', {tone: 'danger'});
        }
      }
    });
  };

  const accounts = h.accounts ?? [], programs = h.programs ?? [];
  const stateLabel = h.state === 'ready' ? <span className="good">可用</span> : h.state === 'checking' ? <span className="inline-flex items-center gap-1.5 dim"><StarRing size={16} label="正在检查" />正在检查</span> : <span className="warn">{stateText(h)}</span>;
  const updateFailed = !h.update_note?.startsWith('已');   // the host begins with 已… when it went well; an older one only told what went wrong
  const updateSub = h.updating
    ? <span className="inline-flex items-center gap-1.5 tint"><StarRing size={15} label="更新中" /><span>{h.update_note || '正在更新…'}</span></span>
    : h.update_note
      ? <span className={updateFailed ? 'warn' : 'good'}>{h.update_note}</span>
      : undefined;

  return (
    <Page title={h.name} up={`/me/machines/${id}`}>
      <Card>
        <Row s wrap t="状态" sub={h.note || undefined} right={stateLabel} />
        {h.version ? <Row s t="版本" right={h.version} /> : null}
        {h.custom ? <OwnRows machine={id} harness={h} online={m.online} /> : null}
        <Row s t="隐藏" right={<Toggle on={Boolean(h.hidden)} label={h.hidden ? '恢复显示' : '隐藏'} disabled={!m.online || busy} onChange={toggleHidden} />} />
        {h.updates ? (
          <Row s wrap t="程序更新" sub={updateSub}
            right={h.updating
              ? <span className="inline-flex items-center gap-1.5 text-[13px] tint"><StarRing size={16} label="更新中" />更新中</span>
              : <Btn size="sm" icon={Download} disabled={!m.online || busy} onClick={updateHarness}>更新</Btn>} />
        ) : null}
      </Card>

      {programs.length > 1 ? (
        <>
          <Label>程序副本</Label>
          <Card>
            {programs.map(p => {
              const chosen = p.path === h.program;
              return <Row s wrap key={p.path} t={p.version || fileName(p.path)} sub={p.path} right={chosen ? <Chosen /> : null}
                onClick={!m.online || busy || chosen ? undefined : () => pickProgram(p.path)} />;
            })}
          </Card>
        </>
      ) : null}

      {h.remembered || h.history ? (
        <>
          <Label>历史数据</Label>
          <Card inset={54}>
            {h.remembered ? <Row s chev={m.online} lead={<Sq icon={Brain} />} t="导入记忆" sub={m.online ? `${h.remembered} 条` : '电脑离线，连接后可导入'} to={m.online ? `${here}/memories` : undefined} /> : null}
            {h.history ? <Row s chev={m.online} lead={<Sq icon={History} />} t="导入会话" sub={m.online ? undefined : '电脑离线，连接后可导入'} to={m.online ? `${here}/sessions` : undefined} /> : null}
          </Card>
        </>
      ) : null}

      {h.custom && !h.login && !accounts.length ? null : <><Label>账户</Label>
      <div className="flex flex-col gap-2.5">
        {accounts.map(a => <AccountCard key={a.id || '__default__'} account={a} online={m.online} busy={busy} canLogin={Boolean(h.login)}
          onRefresh={() => refreshAccount(a.id)} onLogin={() => startLogin(a.id || undefined)} onRemove={a.id ? () => removeAccount(a) : undefined} />)}
        {h.login && (h.many || !accounts.length) ? (
          <Card><Row s chev lead={<Sq icon={Plus} />} t={<span className="tint">{h.many ? '添加账户' : '登录账户'}</span>} label={h.many ? '添加账户' : '登录账户'}
            onClick={!m.online || busy ? undefined : () => startLogin()} /></Card>
        ) : !accounts.length ? <Card><Row s wrap t="未读取到账户信息" sub={m.online ? undefined : '电脑离线，连接后可查看'} /></Card>
          : !h.login && !h.many ? <Card><Row s wrap t="该程序不支持在网页添加多个账户" /></Card> : null}
      </div></>}
      {h.custom ? <><Gap /><Card><Row s danger t="移除程序" onClick={!m.online || busy ? undefined : remove} /></Card></> : null}
    </Page>
  );
}

function AccountCard({account: a, online, busy, canLogin, onRefresh, onLogin, onRemove}: {
  account: Account; online: boolean; busy: boolean; canLogin: boolean; onRefresh: () => void; onLogin: () => void; onRemove?: () => void;
}) {
  const link = safeHref(a.link);
  const now = useQuotaNow(a.quotas);
  const status = a.state === 'ready' ? <span className="good">可用</span>
    : a.state === 'checking' ? <span className="inline-flex items-center gap-1.5 dim"><StarRing size={15} label="正在检查" />正在检查</span>
    : a.state === 'signing_in' ? <span className="inline-flex items-center gap-1.5 tint"><StarRing size={15} label="正在登录" />正在登录</span>
    : <span className="warn">{accountStateText(a.state)}</span>;
  const subParts = [a.id === '' && a.name ? '电脑默认登录' : '', a.note].filter(Boolean);
  return (
    <Card>
      <Row s wrap t={accountName(a)} sub={subParts.length ? subParts.join('，') : undefined} right={status} />
      {link ? <Row s lead={<Sq icon={ExternalLink} />} t={<a className="tint" href={link} target="_blank" rel="noopener noreferrer">打开验证页面</a>} /> : null}
      {a.quotas.length ? <QuotaList quotas={a.quotas} now={now} /> : null}
      {a.quota_at ? <div className="words small py-1.5">额度读取时间：{moment(a.quota_at)}{a.quotas.length ? '' : '（暂未读到新数据）'}</div> : null}
      <div className="flex flex-wrap gap-2 px-2.5 py-2">
        <Btn size="sm" icon={RefreshCw} disabled={!online || busy} onClick={onRefresh}>刷新</Btn>
        {canLogin ? <Btn size="sm" icon={LogIn} disabled={!online || busy} onClick={onLogin}>重新登录</Btn> : null}
        {onRemove ? <Btn size="sm" kind="no" icon={Trash2} disabled={!online || busy} onClick={onRemove}>移除</Btn> : null}
      </div>
    </Card>
  );
}

function MoveAndRemove({machineId, harness, account, others, count, message}: {
  machineId: string; harness: Harness; account: Account; others: Account[]; count: number; message?: string;
}) {
  const close = useClose(), [target, setTarget] = useState(() => others.find(x => x.id === '')?.id ?? others[0]?.id ?? ''), [busy, run] = useBusy();
  const confirm = () => void run(async () => {
    const query = new URLSearchParams({to: target});
    if (await attempt(api('DELETE', `/machines/${machineId}/harnesses/${encodeURIComponent(harness.id)}/accounts/${encodeURIComponent(account.id)}?${query}`), '已迁出并移除账户')) close();
  });
  return (
    <Popup title={`移除 ${accountName(account)}`} action={<Btn kind="danger" disabled={!others.length || busy} onClick={confirm}>迁移并移除</Btn>}>
      <div className="flex flex-col gap-2 pb-3">
        <p className="words">{message || `有 ${count} 个 Bot 正在使用该账户，请选择迁移到的账户：`}</p>
        {others.length ? (
          <Card>{others.map(x => <Row s key={x.id || '__default__'} t={accountName(x)} sub={x.id === '' && x.name ? '电脑默认登录' : accountStateText(x.state) || undefined} right={target === x.id ? <Chosen /> : null} onClick={() => setTarget(x.id)} />)}</Card>
        ) : <Empty>无其他可迁移的账户</Empty>}
      </div>
    </Popup>
  );
}
