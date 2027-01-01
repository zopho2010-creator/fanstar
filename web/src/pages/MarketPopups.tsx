import {useEffect, useState} from 'react';
import {api} from '@/api';
import {useLoad} from '@/lib/load';
import {AppIcon} from '@/panel/AppIcon';
import {Loading} from '@/ui/Mark';
import {
  permitLabels,
  REPORT_REASON_LABEL,
  type ExternalIndex,
  type IndexEntry,
  type MarketCategory,
  type MarketReport,
} from '@/panel/market';
import {Failed} from '@/ui/Pending';
import {Btn, Card, Empty, Label, Row, Search} from '@/ui/parts';
import {attempt, Popup, useBusy, useClose} from '@/ui/popups';
import {About, Categories, useImport} from './marketParts';

interface IndexDetail { id: string; url: string; name: string; updated_at?: number; items: IndexEntry[] }

export function ImportUrlPopup({onDone}: {onDone: (id: string) => void}) {
  const [url, setUrl] = useState(''), [bring, busy] = useImport(onDone), submit = () => bring('url', {url: url.trim()});
  return (
    <Popup title="从网址导入" action={<Btn kind="main" disabled={busy || !url.trim()} onClick={submit}>导入</Btn>}>
      <div className="pb-2">
        <Label>插件文件网址（仅 https）</Label>
        <input className="field" value={url} onChange={e => setUrl(e.target.value)} placeholder="https://example.com/component.fan.json" autoFocus onKeyDown={e => { if (e.key === 'Enter' && !e.nativeEvent.isComposing && url.trim()) submit(); }} />
        <p className="words pt-2">支持从本站或其他繁星站点导出的 .fan.json 文件网址。</p>
      </div>
    </Popup>
  );
}

export function ImportGithubPopup({onDone}: {onDone: (id: string) => void}) {
  const [url, setUrl] = useState(''), [ref, setRef] = useState(''), [path, setPath] = useState(''), [bring, busy] = useImport(onDone);
  const submit = () => bring('github', {url: url.trim(), ref: ref.trim() || undefined, path: path.trim() || undefined});
  return (
    <Popup title="从 GitHub 导入" action={<Btn kind="main" disabled={busy || !url.trim()} onClick={submit}>导入</Btn>}>
      <div className="pb-2">
        <Label>仓库地址</Label>
        <input className="field" value={url} onChange={e => setUrl(e.target.value)} placeholder="https://github.com/owner/repo" autoFocus />
        <Label>分支或标签（可选）</Label>
        <input className="field" value={ref} onChange={e => setRef(e.target.value)} placeholder="main" />
        <Label>子目录（可选）</Label>
        <input className="field" value={path} onChange={e => setPath(e.target.value)} placeholder="components/demo" />
      </div>
    </Popup>
  );
}

export function AddIndexPopup({onDone}: {onDone: () => void}) {
  const close = useClose(), [url, setUrl] = useState(''), [name, setName] = useState(''), [busy, run] = useBusy();
  const submit = () => void run(async () => {
    if (await attempt(api('POST', '/market/indexes', {url: url.trim(), name: name.trim() || undefined}), '已添加')) {
      close();
      onDone();
    }
  });
  return (
    <Popup title="添加市场索引" action={<Btn kind="main" disabled={busy || !url.trim()} onClick={submit}>添加</Btn>}>
      <div className="pb-2">
        <Label>索引 JSON 网址（仅 https）</Label>
        <input className="field" value={url} onChange={e => setUrl(e.target.value)} placeholder="https://example.com/api/market/index" autoFocus />
        <Label>显示名称（可选）</Label>
        <input className="field" value={name} onChange={e => setName(e.target.value)} placeholder="例如：团队内部市场" />
      </div>
    </Popup>
  );
}

export function IndexBrowserPopup({index, categories: initialCats, onImported}: {index: ExternalIndex; categories: MarketCategory[]; onImported: (id: string) => void}) {
  const close = useClose(), [q, setQ] = useState(''), [debouncedQ, setDebouncedQ] = useState(''), [cat, setCat] = useState(''), [bring, busy] = useImport(onImported);
  useEffect(() => { const t = window.setTimeout(() => setDebouncedQ(q.trim()), 300); return () => clearTimeout(t); }, [q]);
  const catData = useLoad<{items: MarketCategory[]}>(initialCats.length ? null : '/market/categories');
  const categories = initialCats.length ? initialCats : (catData.data?.items ?? []);
  const params = new URLSearchParams();
  if (cat) params.set('category', cat);
  if (debouncedQ) params.set('q', debouncedQ);
  const qs = params.toString();
  const detail = useLoad<IndexDetail>(`/market/indexes/${index.id}${qs ? `?${qs}` : ''}`);

  const importItem = (entry: IndexEntry) => bring('url', {url: entry.url}, `已导入“${entry.name}”`);

  return (
    <Popup title={detail.data?.name || index.name} width={640} action={<Btn kind="text" onClick={close}>关闭</Btn>}>
      <div className="pb-2">
        <p className="words truncate pb-2">{index.url}</p>
        <div className="pb-2"><Search value={q} onChange={setQ} placeholder="搜索该索引中的插件" /></div>
        <div className="pb-3"><Categories all list={categories} value={cat} onChange={setCat} /></div>
        {detail.error ? (
          <Failed error={detail.error} retry={detail.reload} />
        ) : detail.loading ? (
          <Loading compact text="正在读取外部索引…" />
        ) : !detail.data?.items.length ? (
          <Empty>{q.trim() || cat ? '无匹配的插件' : '该索引暂无插件'}</Empty>
        ) : (
          <Card inset={54}>
            {detail.data.items.map(entry => {
              const permits = permitLabels(entry.permissions, entry.hosts);
              const meta = [
                entry.author ? `作者：${entry.author}` : '',
                `版本 ${entry.version}`,
                entry.license ? `许可证 ${entry.license}` : '',
                entry.users ? `${entry.users} 人使用` : '',
                permits.length ? `权限：${permits.join('、')}` : '',
              ];
              return (
                <Row
                  key={`${entry.id}-${entry.url}`}
                  s
                  wrap
                  lead={<AppIcon of={entry} size={40} />}
                  t={entry.name}
                  sub={<About of={entry} meta={meta} />}
                  right={<Btn size="sm" kind="soft" disabled={busy || !entry.url} onClick={() => importItem(entry)}>导入</Btn>}
                />
              );
            })}
          </Card>
        )}
      </div>
    </Popup>
  );
}

export function HandleReportPopup({report, action, onDone}: {report: MarketReport; action: 'dismiss' | 'unlist' | 'disable'; onDone: () => void}) {
  const close = useClose(), [note, setNote] = useState(''), [busy, run] = useBusy();
  const title = action === 'dismiss' ? '忽略这条举报' : action === 'unlist' ? '下架插件' : '停用插件';
  const desc = action === 'dismiss'
    ? '标记为已忽略，插件保持现状。'
    : action === 'unlist'
      ? '插件将从市场下架，已添加的聊天可继续使用。'
      : '插件将在所有聊天中停止运行，内容会保留。';
  const submit = () => void run(async () => {
    if (await attempt(api('POST', `/market/reports/${report.id}/handle`, {action, note: note.trim()}), '已处理')) {
      close();
      onDone();
    }
  });
  return (
    <Popup
      title={title}
      action={<Btn kind={action === 'disable' ? 'danger' : 'main'} disabled={busy} onClick={submit}>{action === 'dismiss' ? '忽略' : action === 'unlist' ? '下架' : '停用'}</Btn>}
    >
      <div className="pb-2">
        <p className="words">{report.name ?? report.component_id}，{REPORT_REASON_LABEL[report.reason] ?? report.reason}</p>
        <p className="words pt-1">{desc}</p>
        <Label>{action === 'disable' ? '停用原因 / 备注（可选，最多 300 字）' : '处理说明备注（可选，最多 300 字）'}</Label>
        <textarea className="field" rows={3} maxLength={300} value={note} onChange={e => setNote(e.target.value)} placeholder={action === 'disable' ? '留空则使用举报原因' : '填写处理说明，将存入记录'} autoFocus />
      </div>
    </Popup>
  );
}
