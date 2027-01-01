import {useState} from 'react';
import {CornerLeftUp, Folder, FolderPlus, HardDrive, X} from 'lucide-react';
import {api} from '@/api';
import {useLoad} from '@/lib/load';
import {fileName, folderOf} from '@/sync/select';
import {useStore} from '@/sync/store';
import {editText} from '@/ui/edit';
import {Pending} from '@/ui/Pending';
import {Btn, Chosen, Empty, Ic, Row, Search, Sec, Sq} from '@/ui/parts';
import {attempt, openPopup, Popup, useClose} from '@/ui/popups';

interface Entry { path: string; name: string; refused: string | null }
interface Listing { path: string | null; parent: string | null; refused?: string | null; folders: Entry[] }
interface Choice { machine: string; value: string | null; none: string; /** Several folders are being added: there is no "none". */ only?: boolean; done: (path: string | null) => Promise<unknown> | void }

/** A folder on a computer: the ones used before first, then walking through its drives. */
export const pickDirectory = (choice: Choice) => { openPopup(<Directory {...choice} />); };
function Directory({machine, value, none, only, done}: Choice) {
  const close = useClose(), used = useStore(s => s.machines[machine]?.directories) ?? [], online = useStore(s => s.machines[machine]?.online);
  const [at, setAt] = useState<string | null>(null), [find, setFind] = useState(''), {data, error, loading, reload} = useAsk(machine, at);
  const take = (path: string | null) => { close(); if (path !== value) void done(path); }, go = (path: string | null) => { setFind(''); setAt(path); };
  const wanted = find.trim().toLocaleLowerCase(), fits = (text: string) => text.toLocaleLowerCase().includes(wanted), here = at && data?.path === at && !data.refused;
  const forget = (path: string) => void attempt(api('DELETE', `/machines/${machine}/directories?${new URLSearchParams({path})}`));
  const make = () => editText({title: '新建文件夹', value: '', max: 100, save: async name => { const made = await api<Entry>('POST', `/machines/${machine}/ask`, {op: 'fs.mkdir', args: {path: at, name}}); await reload(); go(made.path); }});
  return (
    <Popup title="选择目录" action={here ? <Btn kind="main" onClick={() => take(at)}>选择</Btn> : null}>
      <div className="h-[min(560px,68dvh)]">
        <div className="flex items-center gap-1"><div className="flex-1"><Search value={find} onChange={setFind} placeholder="搜索文件夹" /></div>{at ? <Ic icon={FolderPlus} label="新建文件夹" onClick={make} /> : null}</div>
        {at ? (
          <><p className="words truncate pt-3 pb-1">{at}</p>
            <Row s lead={<Sq icon={CornerLeftUp} />} t="上一级" onClick={() => go(data?.parent ?? null)} />
            {data?.refused ? <p className="words warn py-1">{data.refused}</p> : null}</>
        ) : (
          <>
            {only || wanted ? null : <Row s lead={<Sq icon={Folder} />} t={none} right={value === null ? <Chosen /> : null} onClick={() => take(null)} />}
            {used.some(fits) ? <Sec>最近使用</Sec> : null}
            {used.filter(fits).map(path => <Row s key={path} lead={<Sq icon={Folder} />} t={fileName(path)} sub={folderOf(path)} right={path === value ? <Chosen /> : <Ic icon={X} label={`从最近使用中移除 ${fileName(path)}`} onClick={() => forget(path)} />} onClick={() => take(path)} />)}
            <Sec>这台电脑</Sec>
          </>
        )}
        {data?.folders.filter(f => fits(f.name)).map(f => <Row s key={f.path} chev lead={<Sq icon={at || !/^[A-Z]:/.test(f.name) ? Folder : HardDrive} />} t={f.name} onClick={() => go(f.path)} />)}
        {online === false ? <Empty>电脑离线，连接后可查看文件夹</Empty> : error || loading ? <Pending of={{error, reload}} /> : at && !data?.folders.length ? <Empty>该目录下没有文件夹</Empty> : null}
      </div>
    </Popup>
  );
}
function useAsk(machine: string, path: string | null) {
  // The computer answers by the gateway; the same way of loading as everywhere.
  const online = useStore(s => s.machines[machine]?.online);
  return useLoad<Listing>(online ? `/machines/${machine}/ask` : null, {op: 'fs.list', args: {path}});
}
