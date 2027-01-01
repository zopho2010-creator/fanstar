import {useState} from 'react';
import {useNavigate, useParams, useSearchParams} from 'react-router-dom';
import {Check, ImagePlus, Plus, X} from 'lucide-react';
import {api, ApiError, apiUrl, fetchCredentials, headers} from '@/api';
import {ChatPicker} from '@/chat/forward';
import {pickFiles} from '@/device';
import {since} from '@/lib/time';
import {useLoad} from '@/lib/load';
import {askToMake} from '@/panel/Add';
import {AppIcon} from '@/panel/AppIcon';
import {useVersion} from '@/panel/convert';
import {PERMITS, readLibrary, useMyComponents, type Component, type Version} from '@/panel/library';
import {
  guessImageMime,
  keepWithConfirm,
  parsePermissionsChanged,
  permitLabels,
  REPORT_REASONS,
  SHOT_ACCEPT,
  type MarketCategory,
  type MarketListing,
  type MarketShot,
} from '@/panel/market';
import {mayArrange} from '@/panel/Panel';
import {download} from '@/panel/values';
import {rowName, closedOf, nameOf} from '@/sync/select';
import {useStore} from '@/sync/store';
import {ChatFace} from '@/ui/Face';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Gap, Hero, Label, Page, Removable, Row, Toggle} from '@/ui/parts';
import {ask, attempt, notify, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {Categories, ShotImage, viewShots} from './marketParts';

/** One component: mine, or one somebody shows me. `at`: opened from the place where it is; `from` and `v`: from a card. */
export default function ComponentPage() {
  const {id = ''} = useParams(), [query] = useSearchParams(), {data, error, reload} = useLoad<Component>(`/components/${id}`), {items, ready, pending} = useMyComponents(), s = useStore(), go = useNavigate(), [busy, run] = useBusy(), [all, setAll] = useState(false);
  const hasListing = Boolean(data?.author_id && data.listed_state);
  const listing = useLoad<MarketListing>(hasListing ? `/market/listings/${id}` : null);

  const own = items.find(i => i.id === id), at = query.get('at'), here = data?.chats.find(c => c.placement_id === at), shownVersion = Number(query.get('v')) || here?.version || own?.version;
  const v = data?.versions.find(x => x.version === shownVersion) ?? data?.versions[0], m = v?.manifest, newest = data?.versions[0];
  if (error || !data || !v || !m || !newest || !ready) return <Page up="/components"><Pending of={error || !data ? {error, reload} : pending} /></Page>;

  const admin = s.me?.role === 'admin';
  const by = data.author_id, builtin = !by, isAuthor = by === s.me?.id;
  const author = builtin ? '内置' : isAuthor ? `由你制作，版本 ${v.version}` : `作者：${nameOf(s, by)}，版本 ${v.version}`;
  const uses = (own ? items.find(i => i.id === id)!.chats : data.chats).filter(c => s.chats[c.chat_id]);

  const again = async () => { await Promise.all([reload(), readLibrary().catch(() => {}), hasListing ? listing.reload() : Promise.resolve()]); };
  const work = (what: () => Promise<unknown>, done?: string) => void run(async () => { if (await attempt(what(), done)) await again(); });

  /** More than it had before is asked for again. */
  const agrees = async (next: Version, before?: Version) => {
    const more = permitLabels(next.manifest.permissions, next.manifest.hosts).filter(x => !before || !permitLabels(before.manifest.permissions, before.manifest.hosts).includes(x));
    return !before || !more.length || ask({title: '新版本需要更多权限', body: more.join('、'), yes: '同意', danger: false});
  };
  const version = (n: number) => data.versions.find(x => x.version === n);
  const keep = (next: Version) => void run(async () => {
    if (await keepWithConfirm(id, next.version, {from: query.get('from') ?? undefined, doneText: own ? '已更新' : '已添加到我的插件'})) {
      await again();
    }
  });
  const turn = (placement: string, next: Version, before?: Version) => void run(async () => {
    const ok = await agrees(next, before);
    if (!ok) return;
    try {
      await useVersion(placement, next, Boolean(before));
      notify('已更新', {tone: 'good'});
      await again();
    } catch (err) {
      const added = parsePermissionsChanged(err);
      if (!added) {
        notify(err instanceof ApiError ? err.message : '更新失败，请重试', {tone: 'danger'});
        return;
      }
      const labels = permitLabels(added.added_permissions, added.added_hosts);
      const yes = await ask({title: '新版本需要更多权限', body: labels.length ? `新增：${labels.join('、')}` : '请确认权限变更后继续更新。', yes: '同意并更新', danger: false});
      if (yes && await attempt(useVersion(placement, next, true), '已更新')) await again();
    }
  });
  const place = (chat: string) => work(() => api('POST', `/chats/${chat}/components`, {component_id: id, version: own?.version ?? v.version}));
  const change = () => run(async () => {
    let target = id;
    if (!isAuthor && !await attempt(api<{id: string}>('POST', `/components/${id}/copy`, {version: v.version}).then(r => { target = r.id; }))) return;
    await readLibrary().catch(() => {});
    askToMake(undefined, go, `修改插件“${m.name}”（${target}）：`);
  });
  const others = Object.values(s.chats).filter(c => !c.parent_id && !uses.some(u => u.chat_id === c.id) && !closedOf(s, c) && mayArrange(c, s.me?.id)).sort((a, b) => b.last_seq - a.last_seq);
  const code = async () => { await attempt(api<{html: string}>('GET', `/code/${v.hash}`).then(({html}) => { openPopup(<Popup title="代码" width={760}><div className="box"><div className="code">{html}</div></div></Popup>); })); };

  const openPublish = () => openPopup(
    <PublishPopup
      componentId={id}
      versions={data.versions}
      defaultVersion={v.version}
      defaultCategory={data.listed_category || listing.data?.category || 'other'}
      defaultSummary={listing.data?.summary || ''}
      isListed={data.listed_state === 'listed'}
      onDone={async () => {
        await Promise.all([reload(), readLibrary().catch(() => {})]);
        await listing.reload();
      }}
    />,
  );

  const openReport = () => openPopup(<ReportPopup componentId={id} name={m.name} />);
  const openDisable = () => openPopup(<DisablePopup componentId={id} name={m.name} onDone={() => void again()} />);
  const enableComponent = () => void ask({title: `恢复插件“${m.name}”？`, body: '恢复后，已添加的聊天可重新运行。', yes: '恢复', danger: false}).then(yes => {
    if (yes) work(() => api('DELETE', `/market/components/${id}/disable`), '已恢复');
  });

  const shots = listing.data?.shots ?? [];
  const canManageShots = Boolean(isAuthor && !data.disabled && hasListing);
  const canDeleteShots = Boolean((isAuthor || admin) && hasListing);
  const uploadShot = async () => {
    const [file] = await pickFiles({accept: SHOT_ACCEPT, many: false});
    if (file) await run(async () => { if (await attempt(api('POST', `/market/listings/${id}/shots`, new Blob([file], {type: guessImageMime(file)})), '截图已上传')) await listing.reload(); });
  };
  const removeShot = (shot: MarketShot) => void ask({title: '删除这张截图？', yes: '删除'}).then(yes => {
    if (yes) work(() => api('DELETE', `/market/listings/${id}/shots/${shot.id}`), '已删除');
  });

  return (
    <Page up="/components">
      <Hero face={<AppIcon of={m} size={76} />} title={m.name} sub={author}>
        {builtin || data.disabled ? null : own ? <Btn kind="main" onClick={() => openPopup(<ChatPicker title="分享给" what={`[插件] ${m.name}`} send={to => api('POST', `/components/${id}/share`, {...to, version: own.version})} done="已分享" />)}>分享</Btn>
          : <Btn kind="main" disabled={busy} onClick={() => keep(v)}>{here ? '添加到我的插件' : '添加'}</Btn>}
      </Hero>

      {data.disabled ? (
        <Card>
          <Row
            s
            wrap
            t={<span className="bad">已被管理员停用</span>}
            sub={data.disabled_reason || '所有地方已停止运行，内容保留'}
            right={admin && !builtin ? <Btn size="sm" kind="soft" disabled={busy} onClick={enableComponent}>恢复插件</Btn> : undefined}
          />
        </Card>
      ) : null}
      {data.listed_state === 'unlisted' ? <Card><Row s wrap t="已从市场下架" sub="已添加的聊天可继续使用" /></Card> : null}
      {m.about ? <p className="px-2.5 pb-4">{m.about}</p> : null}
      {listing.data?.summary && listing.data.summary !== m.about ? <p className="words pb-4">市场简介：{listing.data.summary}</p> : null}
      {m.license && !data.origin_author && (!data.origin_author_id || data.origin_author_id === by) ? <p className="words pb-4">许可证 {m.license}</p> : null}
      {data.origin_author_id && data.origin_author_id !== by ? <p className="words pb-4">基于{nameOf(s, data.origin_author_id)}的插件修改{m.license ? `，许可证 ${m.license}` : ''}</p> : data.origin_author ? <p className="words pb-4">原作者：{data.origin_author}{m.license ? `，许可证 ${m.license}` : ''}</p> : null}

      {hasListing && (shots.length > 0 || canManageShots) ? (
        <>
          <Label>市场截图</Label>
          <Card>
            <div className="p-2.5">
              {shots.length ? (
                <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
                  {shots.map((shot, idx) => (
                    <Removable key={shot.id} className="block" label={`删除截图 ${idx + 1}`} disabled={busy} onRemove={canDeleteShots ? () => removeShot(shot) : undefined}>
                      <button type="button" aria-label={`预览截图 ${idx + 1}`} className="block w-full overflow-hidden rounded-xl bg-fill2" onClick={() => viewShots(m.name, shots, idx)}><ShotImage url={shot.url} alt={`${m.name} 截图 ${idx + 1}`} className="block aspect-[4/3] w-full object-cover" /></button>
                    </Removable>
                  ))}
                </div>
              ) : (
                <p className="dim py-2 text-center text-[13px]">暂无截图</p>
              )}
              {canManageShots ? (
                <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2">
                  <span className="dim text-[12px]">最多 6 张，单张不超过 5 MB（已传 {shots.length} / 6）</span>
                  <Btn size="sm" kind="soft" icon={ImagePlus} disabled={busy || shots.length >= 6} onClick={() => void uploadShot()}>
                    上传截图
                  </Btn>
                </div>
              ) : null}
            </div>
          </Card>
        </>
      ) : null}

      {own && !data.disabled && newest.version > own.version ? <Card><Row s wrap t={`有新版本 ${newest.version}`} sub={newest.manifest.news} right={<Btn size="sm" kind="soft" disabled={busy} onClick={() => keep(newest)}>更新</Btn>} /></Card> : null}
      {here && !own && !data.disabled && newest.version > here.version ? <Card><Row s wrap t={`当前版本 ${here.version}，有新版本 ${newest.version}`} sub={newest.manifest.news} right={<Btn size="sm" kind="soft" disabled={busy} onClick={() => turn(here.placement_id, newest, version(here.version))}>更新</Btn>} /></Card> : null}

      {own || uses.length ? (
        <><Label>已添加到的聊天</Label><Card inset={54}>
          {uses.map(u => { const chat = s.chats[u.chat_id], old = own && u.version < own.version; return (
            <Row s key={u.placement_id} lead={<ChatFace chat={chat} size={32} />} t={rowName(s, chat)} sub={old ? `当前版本 ${u.version}` : ''} label={rowName(s, chat)} onClick={() => go(`/chat/${chat.id}/c/${u.placement_id}`)}
              right={<>{old && !builtin && !data.disabled ? <Btn size="sm" kind="soft" disabled={busy} onClick={() => turn(u.placement_id, version(own.version)!, version(u.version))}>更新</Btn> : null}<Toggle on disabled={busy || !mayArrange(chat, s.me?.id)} label={`位于${rowName(s, chat)}`} onChange={() => void ask({title: `从${rowName(s, chat)}移除？`, body: '移除后所有成员将无法查看。内容保留 30 天，期间可恢复。', yes: '移除'}).then(yes => { if (yes) work(() => api('PATCH', `/placements/${u.placement_id}`, {removed: true})); })} /></>} />
          ); })}
          {!data.disabled ? (all ? others : others.slice(0, uses.length ? 0 : 3)).map(chat => <Row s key={chat.id} lead={<ChatFace chat={chat} size={32} />} t={rowName(s, chat)} right={<Toggle on={false} disabled={busy} label={`位于${rowName(s, chat)}`} onChange={() => place(chat.id)} />} />) : null}
          {!data.disabled && !all && others.length > (uses.length ? 0 : 3) ? <Row s t={<span className="tint">添加到其他聊天</span>} label="添加到其他聊天" right={<Plus className="i chev" />} onClick={() => setAll(true)} /> : null}
        </Card></>
      ) : null}

      <Label>所需权限</Label>
      <Card inset={42}>
        <Row s lead={<Check className="i good" />} t="该插件在当前聊天中的内容" />
        {m.permissions.map(p => <Row s key={p} lead={<Check className="i good" />} t={PERMITS[p]?.[0] ?? p} sub={PERMITS[p]?.[1]} />)}
        {m.hosts.map(h => <Row s key={h} lead={<Check className="i warn" />} t={`从 ${h} 读取内容`} />)}
      </Card>
      {m.native ? null : <><Label>无权访问</Label><Card inset={42}><Row s lead={<X className="i dim" />} t="聊天记录和登录信息" /><Row s lead={<X className="i dim" />} t={m.hosts.length ? '你的电脑和其他网站' : '你的电脑和网络'} /></Card></>}

      {builtin ? null : (
        <><Gap /><Card>
          <Row s chev t={isAuthor ? '由 Bot 修改' : '由 Bot 修改副本'} onClick={() => void change()} />
          {data.versions.length > 1 && own ? <Row s chev t="历史版本" right={`当前 ${own.version}`} onClick={() => openPopup(<Versions list={data.versions} now={own.version} pick={keep} />)} /> : null}
          {own ? null : <Row s chev t="由我的 Bot 检查代码" onClick={() => askToMake(undefined, go, `请检查插件“${m.name}”（${id}，版本 ${v.version}）的代码是否存在问题。`)} />}
          <Row s chev t="查看代码" onClick={() => void code()} />
          {!data.disabled ? <Row s t="导出文件" onClick={() => void attempt(fetch(apiUrl(`/components/${id}/export?version=${v.version}`), {credentials: fetchCredentials(), headers: headers()}).then(async r => { if (!r.ok) throw new Error('导出失败'); download(`${m.name}.fan.json`, await r.blob()); }))} /> : null}
          {isAuthor && !data.disabled ? <Row s chev t={data.listed_state === 'listed' ? '更新上架版本' : '发布到市场'} onClick={openPublish} /> : null}
          {(isAuthor || admin) && data.listed_state === 'listed' ? <Row s danger t="从市场下架" onClick={() => void ask({title: '从市场下架？', body: '已添加的聊天可继续使用，并显示下架说明。', yes: '下架'}).then(yes => { if (yes) work(() => api('DELETE', `/market/listings/${id}`), '已下架'); })} /> : null}
          {!isAuthor ? <Row s chev t="举报插件" onClick={openReport} /> : null}
          {admin && !data.disabled ? <Row s danger chev t="停用插件" onClick={openDisable} /> : null}
          {admin && data.disabled ? <Row s t="恢复插件" onClick={enableComponent} /> : null}
        </Card></>
      )}
      {own ? <><Gap /><Card><Row s danger t="从我的插件中删除" onClick={() => void ask({title: '从我的插件中删除？', body: '已添加到聊天的不受影响。', yes: '删除'}).then(async yes => { if (yes && await attempt(api('DELETE', `/components/${id}/keep`))) { await readLibrary().catch(() => {}); go('/components', {replace: true}); } })} /></Card></> : null}
    </Page>
  );
}

function Versions({list, now, pick}: {list: Version[]; now: number; pick: (v: Version) => void}) {
  return <Popup title="历史版本"><div className="pb-2"><Card>{list.map(v => <Row s wrap key={v.version} t={`版本 ${v.version}`} sub={v.manifest.news || since(v.created_at)} right={v.version === now ? '使用中' : <Btn size="sm" onClick={() => pick(v)}>使用此版本</Btn>} />)}</Card><p className="words pt-3">聊天中的版本不会同步变更，请在上方分别更新。</p></div></Popup>;
}

function PublishPopup({
  componentId, versions, defaultVersion, defaultCategory, defaultSummary, isListed, onDone,
}: {
  componentId: string; versions: Version[]; defaultVersion: number; defaultCategory: string; defaultSummary: string; isListed: boolean; onDone: () => Promise<void>;
}) {
  const close = useClose(), [busy, run] = useBusy();
  const cats = useLoad<{items: MarketCategory[]}>('/market/categories');
  const [category, setCategory] = useState(defaultCategory || 'other');
  const [version, setVersion] = useState(defaultVersion);
  const [summary, setSummary] = useState(defaultSummary);

  const submit = () => void run(async () => {
    if (await attempt(api('POST', '/market/listings', {component_id: componentId, version, category, summary: summary.trim()}), isListed ? '已更新上架信息' : '已发布到市场')) {
      close();
      await onDone();
    }
  });

  return (
    <Popup title={isListed ? '更新上架信息' : '发布到市场'} action={<Btn kind="main" disabled={busy} onClick={submit}>{isListed ? '保存' : '发布'}</Btn>}>
      <div className="pb-2">
        <Label>分类</Label>
        <Pending of={cats} />
        <Categories list={cats.data?.items ?? []} value={category} onChange={setCategory} />
        <Label>一句话简介（可选，最多 200 字）</Label>
        <input className="field" maxLength={200} value={summary} onChange={e => setSummary(e.target.value)} placeholder="介绍插件的用途" />
        <Label>上架版本</Label>
        <Card>
          {versions.map(v => (
            <Row
              key={v.version}
              s
              t={`版本 ${v.version}`}
              sub={v.manifest.news || since(v.created_at)}
              right={version === v.version ? <Check className="i tint" /> : undefined}
              onClick={() => setVersion(v.version)}
            />
          ))}
        </Card>
      </div>
    </Popup>
  );
}

function ReportPopup({componentId, name}: {componentId: string; name: string}) {
  const close = useClose(), [busy, run] = useBusy();
  const [reason, setReason] = useState<string>('other');
  const [detail, setDetail] = useState('');

  const submit = () => void run(async () => {
    if (await attempt(api('POST', '/market/reports', {component_id: componentId, reason, detail: detail.trim()}), '已提交举报')) {
      close();
    }
  });

  return (
    <Popup title="举报插件" action={<Btn kind="danger" disabled={busy} onClick={submit}>提交举报</Btn>}>
      <div className="pb-2">
        <p className="words">举报“{name}”，管理员会收到并核查。</p>
        <Label>举报原因</Label>
        <Card>
          {REPORT_REASONS.map(r => (
            <Row
              key={r.id}
              s
              t={r.label}
              right={reason === r.id ? <Check className="i tint" /> : undefined}
              onClick={() => setReason(r.id)}
            />
          ))}
        </Card>
        <Label>补充说明（可选，最多 500 字）</Label>
        <textarea className="field" rows={3} maxLength={500} value={detail} onChange={e => setDetail(e.target.value)} placeholder="描述具体问题，方便管理员核查" />
      </div>
    </Popup>
  );
}

function DisablePopup({componentId, name, onDone}: {componentId: string; name: string; onDone: () => void}) {
  const close = useClose(), [reason, setReason] = useState(''), [busy, run] = useBusy();
  const submit = () => void run(async () => {
    if (await attempt(api('POST', `/market/components/${componentId}/disable`, {reason: reason.trim()}), '已停用')) {
      close();
      onDone();
    }
  });
  return (
    <Popup title="停用插件" action={<Btn kind="danger" disabled={busy || !reason.trim()} onClick={submit}>停用</Btn>}>
      <div className="pb-2">
        <p className="words">停用“{name}”后，所有聊天里会立即停止运行，原有内容会保留，随时可以恢复。</p>
        <Label>停用原因（必填，1–300 字）</Label>
        <textarea className="field" rows={3} maxLength={300} value={reason} onChange={e => setReason(e.target.value)} placeholder="例如：发现恶意行为或严重故障" autoFocus />
      </div>
    </Popup>
  );
}
