import {useState} from 'react';
import {useLocation, useNavigate} from 'react-router-dom';
import {FileUp, Plus, Sparkles} from 'lucide-react';
import {api, ApiError} from '@/api';
import {pickFiles} from '@/device';
import {useKeepScroll} from '@/lib/keepScroll';
import {askToMake} from '@/panel/Add';
import {AppIcon} from '@/panel/AppIcon';
import {readLibrary, useMyComponents} from '@/panel/library';
import {nameOf} from '@/sync/select';
import {useStore} from '@/sync/store';
import {Pending} from '@/ui/Pending';
import {Btn, Empty, Ic, Row, Search, Sec} from '@/ui/parts';
import {attempt, Menu, progress} from '@/ui/popups';

/** The components I have, wherever they came from. */
export function Components() {
  const {items, own, ready, pending} = useMyComponents(), s = useStore(), {pathname} = useLocation(), go = useNavigate(), box = useKeepScroll('components'), [find, setFind] = useState('');
  const wanted = find.trim().toLocaleLowerCase(), fits = (x: {name: string}) => x.name.toLocaleLowerCase().includes(wanted), mine = items.filter(fits), rest = own.filter(fits);
  const row = (x: {id: string; name: string; icon: string; color: number}, sub: string, right = '') => <Row key={x.id} to={`/components/${x.id}`} on={pathname === `/components/${x.id}`} lead={<AppIcon of={x} size={40} />} t={x.name} sub={sub} right={right ? <span className="tint">{right}</span> : undefined} />;
  const bring = async () => {
    const [file] = await pickFiles({accept: '.json,.fan', many: false});
    if (!file) return;
    const notice = progress(`正在导入 ${file.name}…`);
    try {
      await attempt((async () => {
        let content: unknown;
        try { content = JSON.parse(await file.text()); } catch { throw new ApiError('不是有效的插件文件', 422, 'bad_component'); }
        const {id} = await api<{id: string}>('POST', '/components', content);
        await readLibrary(); go(`/components/${id}`);
      })(), '导入成功');
    } finally {
      notice.close();
    }
  };
  return (
    <>
      <header className="top"><h1 className="big">插件</h1><Menu trigger={<Ic icon={Plus} label="添加" />} items={() => [{icon: Sparkles, label: '由 Bot 制作', on: () => askToMake(undefined, go)}, {icon: FileUp, label: '从文件导入', on: () => void bring()}]} /></header>
      <div className="list scrolls" ref={box}>
        <div className="px-1 pt-0.5 pb-2"><Search value={find} onChange={setFind} placeholder="搜索插件" /></div>
        <Row to="/components/market" on={pathname === '/components/market'} t="插件市场" />
        {mine.length ? <><Sec n={mine.length}>我的插件</Sec>{mine.map(m => row(m, [m.author_id === s.me?.id ? '' : `作者：${nameOf(s, m.author_id)}`, m.chats.length ? `已用于 ${m.chats.length} 个聊天` : ''].filter(Boolean).join('，') || '未添加到聊天', m.latest > m.version ? '有新版本' : ''))}</> : null}
        <Pending of={pending} />
        {ready && !mine.length && !wanted ? <Empty>暂无插件<br /><Btn kind="soft" className="mt-4" onClick={() => askToMake(undefined, go)}>由 Bot 制作</Btn></Empty> : null}
        {rest.length ? <><Sec n={rest.length}>内置</Sec>{rest.map(o => row(o, ''))}</> : null}
        {wanted && !mine.length && !rest.length ? <Empty>无搜索结果</Empty> : null}
      </div>
    </>
  );
}
