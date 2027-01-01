import {editText, pickOne} from '@/ui/edit';
import {Row} from '@/ui/parts';
import {newPack, usePacks} from './parts';

const NONE = '', NEW = 'new';

/** Which pack a Bot has, and choosing another. */
export function PackRow({t = '能力包', value, change}: {t?: string; value: string | null; change: (id: string | null) => void}) {
  const packs = usePacks();
  return (
    <Row
      s
      chev
      t={t}
      right={packs.find(p => p.id === value)?.name ?? '未设置'}
      onClick={() => pickOne({
        title: '能力包',
        value: value ?? NONE,
        again: NEW,
        list: [{value: NONE, name: '未设置'}, ...packs.map(p => ({value: p.id, name: p.name})), {value: NEW, name: '新建能力包'}],
        done: id => { if (id === NEW) editText({title: '新建能力包', value: '', max: 30, hint: '名称', save: name => newPack(name).then(change)}); else change(id || null); },
      })}
    />
  );
}
