import {useState} from 'react';
import {useNavigate} from 'react-router-dom';
import {FileUp, GitBranch, Link2, Plus} from 'lucide-react';
import {api} from '@/api';
import {useLoad} from '@/lib/load';
import {usePages} from '@/lib/pages';
import {moment} from '@/lib/time';
import {AppIcon} from '@/panel/AppIcon';
import {Loading} from '@/ui/Mark';
import {readLibrary} from '@/panel/library';
import {
  importComponentFile,
  keepWithConfirm,
  REPORT_REASON_LABEL,
  type ExternalIndex,
  type MarketCategory,
  type MarketListing,
  type MarketReport,
} from '@/panel/market';
import {useStore} from '@/sync/store';
import {Failed} from '@/ui/Pending';
import {Btn, Card, Empty, Page, Row, Search, Seg} from '@/ui/parts';
import {ask, attempt, Menu, openPopup, useBusy} from '@/ui/popups';
import {AddIndexPopup, HandleReportPopup, ImportGithubPopup, ImportUrlPopup, IndexBrowserPopup} from './MarketPopups';
import {About, Categories, More, ShotImage, Standing, viewShots} from './marketParts';

interface BrowseResult { items: MarketListing[]; total: number; limit: number; offset: number; categories: MarketCategory[] }

export default function MarketPage() {
  const s = useStore(), admin = s.me?.role === 'admin', go = useNavigate(), [busy, run] = useBusy();
  const [tab, setTab] = useState<'browse' | 'indexes' | 'reports'>('browse');
  const [cat, setCat] = useState(''), [q, setQ] = useState('');
  const [showUnlisted, setShowUnlisted] = useState(false), [showDisabled, setShowDisabled] = useState(false);

  const params = new URLSearchParams({...(cat && {category: cat}), ...(q.trim() && {q: q.trim()}), ...(admin && showUnlisted && {include_unlisted: 'true'}), ...(admin && showDisabled && {include_disabled: 'true'})}).toString();
  const browse = usePages<MarketListing, BrowseResult>(`/market${params && `?${params}`}`, x => x.component_id), {items} = browse, categories = browse.data?.categories ?? [];
  const indexes = useLoad<{items: ExternalIndex[]}>(tab === 'indexes' ? '/market/indexes' : null);

  const [reportState, setReportState] = useState<'open' | 'dismissed' | 'actioned'>('open');
  const reports = usePages<MarketReport>(tab === 'reports' && admin ? `/market/reports?state=${reportState}` : null, x => x.id);

  const keep = (item: MarketListing) => void run(async () => {
    const isUpdate = item.in_library && item.installed_version != null && item.installed_version < item.version;
    const ok = await keepWithConfirm(item.component_id, item.version, {doneText: isUpdate ? '已更新' : '已添加到我的插件'});
    if (ok) await Promise.all([browse.reload(), readLibrary().catch(() => {})]);
  });

  const onImported = (id: string) => {
    void readLibrary().catch(() => {});
    go(`/components/${id}`);
  };

  const importMenu = () => [
    {icon: FileUp, label: '从文件导入', on: () => void run(async () => { const id = await importComponentFile(); if (id) onImported(id); })},
    {icon: Link2, label: '从网址导入', on: () => openPopup(<ImportUrlPopup onDone={onImported} />)},
    {icon: GitBranch, label: '从 GitHub 导入', on: () => openPopup(<ImportGithubPopup onDone={onImported} />)},
  ];

  const openIndex = (index: ExternalIndex) => {
    openPopup(<IndexBrowserPopup index={index} categories={categories} onImported={onImported} />);
  };

  const addIndex = () => openPopup(<AddIndexPopup onDone={() => void indexes.reload()} />);

  const deleteIndex = (x: ExternalIndex) => void run(async () => {
    const yes = await ask({title: `删除索引“${x.name}”？`, body: '删除后不影响已经导入的插件。', yes: '删除'});
    if (yes && await attempt(api('DELETE', `/market/indexes/${x.id}`), '已删除')) await indexes.reload();
  });

  const openHandleReport = (r: MarketReport, action: 'dismiss' | 'unlist' | 'disable') => {
    openPopup(<HandleReportPopup report={r} action={action} onDone={() => { void reports.reload(); void browse.reload(); }} />);
  };

  return (
    <Page
      title="插件市场"
      up="/components"
      right={<Menu trigger={<Btn size="sm" kind="soft" icon={Plus}>导入</Btn>} items={importMenu} />}
    >
      <Seg className="mb-3" value={tab} list={[['browse', '市场'], ['indexes', '外部索引'], ...(admin ? [['reports', '举报管理'] as const] : [])]} onChange={setTab} />

      {tab === 'browse' ? (
        <>
          <div className="pb-2"><Search value={q} onChange={setQ} placeholder="按名称或说明搜索" /></div>
          <div className="pb-3">
            <Categories all list={categories} value={cat} onChange={setCat}>
              {admin ? <><Btn size="sm" kind={showUnlisted ? 'soft' : 'text'} onClick={() => setShowUnlisted(v => !v)}>含下架</Btn><Btn size="sm" kind={showDisabled ? 'soft' : 'text'} onClick={() => setShowDisabled(v => !v)}>含停用</Btn></> : null}
            </Categories>
          </div>

          {browse.error ? (
            <Failed error={browse.error} retry={browse.reload} />
          ) : browse.busy === 'first' && !items.length ? (
            <Loading text="正在加载市场插件…" />
          ) : !items.length ? (
            <Empty>{q.trim() || cat ? '无匹配的插件' : '暂无上架插件'}</Empty>
          ) : (
            <>
              <div className="flex flex-col gap-2.5">
                {items.map(item => {
                  const canUpdate = item.in_library && item.installed_version != null && item.installed_version < item.version;
                  return (
                    <div key={item.component_id} className="card">
                      <Row
                        s
                        wrap
                        lead={<AppIcon of={item} size={42} />}
                        t={<span className="flex flex-wrap items-center gap-1.5"><span>{item.name}</span><Standing disabled={item.disabled} unlisted={item.state === 'unlisted'} /></span>}
                        sub={<About of={item} meta={[item.author_name && `作者：${item.author_name}`, item.user_count > 0 && `${item.user_count} 人使用`]} />}
                        onClick={() => go(`/components/${item.component_id}`)}
                        right={
                          item.disabled ? <span className="bad small">已停用</span>
                            : canUpdate ? <Btn size="sm" kind="soft" disabled={busy} onClick={e => { e.stopPropagation(); keep(item); }}>更新</Btn>
                              : item.in_library ? <span className="dim small">已添加</span>
                                : <Btn size="sm" kind="soft" disabled={busy} onClick={e => { e.stopPropagation(); keep(item); }}>添加</Btn>
                        }
                      />
                      {item.shots?.length ? (
                        <div className="flex gap-2 overflow-x-auto overflow-y-hidden px-3 pt-1 pb-2.5">
                          {item.shots.map((shot, idx) => (
                            <button
                              key={shot.id}
                              type="button"
                              aria-label={`查看 ${item.name} 截图 ${idx + 1}`}
                              className="shrink-0 overflow-hidden rounded-lg bg-fill2"
                              onClick={() => viewShots(item.name, item.shots, idx)}
                            >
                              <ShotImage url={shot.url} alt={`${item.name} 截图 ${idx + 1}`} className="block h-16 w-24 object-cover" />
                            </button>
                          ))}
                        </div>
                      ) : null}
                    </div>
                  );
                })}
              </div>
              <More n={items.length} total={browse.total} busy={browse.busy === 'more'} more={browse.more} />
            </>
          )}
        </>
      ) : null}

      {tab === 'indexes' ? (
        <>
          {admin ? <div className="pb-3"><Btn size="sm" kind="soft" icon={Plus} onClick={addIndex}>添加索引网址</Btn></div> : null}
          {indexes.error ? (
            <Failed error={indexes.error} retry={indexes.reload} />
          ) : indexes.loading ? (
            <Loading text="正在加载外部索引…" />
          ) : !indexes.data?.items.length ? (
            <Empty>暂无外部索引</Empty>
          ) : (
            <Card>
              {indexes.data.items.map(x => (
                <Row
                  key={x.id}
                  s
                  wrap
                  chev
                  t={x.name}
                  sub={x.url}
                  onClick={() => openIndex(x)}
                  right={admin ? <Btn size="sm" kind="no" disabled={busy} onClick={e => { e.stopPropagation(); deleteIndex(x); }}>删除</Btn> : undefined}
                />
              ))}
            </Card>
          )}
        </>
      ) : null}

      {tab === 'reports' && admin ? (
        <>
          <Seg className="mb-3" value={reportState} list={[['open', '待处理'], ['dismissed', '已忽略'], ['actioned', '已处理']]} onChange={setReportState} />
          {reports.error ? (
            <Failed error={reports.error} retry={reports.reload} />
          ) : reports.busy === 'first' && !reports.items.length ? (
            <Loading text="正在加载举报列表…" />
          ) : !reports.items.length ? (
            <Empty>{reportState === 'open' ? '暂无待处理的举报' : reportState === 'dismissed' ? '暂无已忽略的举报' : '暂无已处理的举报'}</Empty>
          ) : (
            <>
              <div className="flex flex-col gap-2.5">
                {reports.items.map(r => (
                  <div key={r.id} className="card">
                    <Row
                      s
                      wrap
                      t={
                        <span className="flex flex-wrap items-center gap-1.5">
                          <button type="button" className="tint text-left font-medium" onClick={() => go(`/components/${r.component_id}`)}>
                            {r.name ?? r.component_id}
                          </button>
                          <Standing disabled={r.disabled} unlisted={r.listed_state === 'unlisted'} />
                        </span>
                      }
                      sub={
                        <span className="flex flex-col gap-1">
                          <span>
                            {[
                              r.author_name ? `作者：${r.author_name}` : '',
                              r.reporter_name ? `举报人：${r.reporter_name}` : '',
                              `原因：${REPORT_REASON_LABEL[r.reason] ?? r.reason}`,
                              r.created_at ? moment(r.created_at) : '',
                            ].filter(Boolean).join('，')}
                          </span>
                          {r.detail ? <span>说明：{r.detail}</span> : null}
                          {r.state !== 'open' ? (
                            <span style={{color: r.state === 'actioned' ? 'var(--good)' : 'var(--ink3)'}}>
                              结果：{r.state === 'dismissed' ? '已忽略' : '已处理'}
                              {r.resolution ? `，${r.resolution}` : ''}
                              {r.handled_at ? `，${moment(r.handled_at)}` : ''}
                            </span>
                          ) : null}
                        </span>
                      }
                    />
                    {r.state === 'open' ? (
                      <div className="flex flex-wrap justify-end gap-1.5 px-3 pt-1 pb-2.5">
                        <Btn size="sm" onClick={() => openHandleReport(r, 'dismiss')}>忽略</Btn>
                        <Btn size="sm" onClick={() => openHandleReport(r, 'unlist')}>下架</Btn>
                        <Btn size="sm" kind="no" onClick={() => openHandleReport(r, 'disable')}>停用</Btn>
                      </div>
                    ) : null}
                  </div>
                ))}
              </div>
              <More n={reports.items.length} total={reports.total} busy={reports.busy === 'more'} more={reports.more} />
            </>
          )}
        </>
      ) : null}
    </Page>
  );
}
