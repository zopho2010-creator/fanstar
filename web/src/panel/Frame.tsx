import {useEffect, useRef, useState} from 'react';
import {avatarUrl, fetchCredentials, fileUrl, gatewayUrl, headers} from '@/api';
import {upload} from '@/chat/attachments';
import {viewPictures} from '@/ui/viewer';
import {pickFiles} from '@/device';
import type {Edit, Item, Manifest} from '@/protocol';
import {inside, nameOf} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {COLORS, hueOf, letterOf, SHAPES} from '@/ui/Face';
import {Btn} from '@/ui/parts';
import {ask, attempt, notify, openPopup} from '@/ui/popups';
import {itemKey} from './contents';
import {FormBox, PICTURES, type Form} from './FormBox';

export interface BarButton { icon: string; label: string; press: () => void }
interface Props {
  chat?: Chat; hash: string; componentId?: string; manifest: Manifest; items: Map<string, Item>;
  /** Nothing leaves this page: made-up contents, for a look at it. */
  preview?: boolean; wide?: boolean;
  write: (edits: Edit[]) => Promise<unknown>; open?: (collection: string, id: string) => void; say?: (text: string) => Promise<boolean>;
  onBar?: (buttons: BarButton[]) => void; onTrouble?: (error: string) => void; fix?: (error: string) => void;
}

const pictures = new Map<string, Promise<string>>();
/** A frame without an origin cannot load a face by its address: it gets the picture itself. */
function pictureOf(url: string): Promise<string> {
  let picture = pictures.get(url);
  if (!picture) {
    picture = fetch(url, {credentials: fetchCredentials(), headers: headers()}).then(r => (r.ok ? r.blob() : Promise.reject(new Error('gone')))).then(blob => new Promise<string>((done, no) => { const r = new FileReader(); r.onload = () => done(r.result as string); r.onerror = no; r.readAsDataURL(blob); }));
    picture.catch(() => pictures.delete(url));
    pictures.set(url, picture);
  }
  return picture;
}
const theme = () => document.documentElement.dataset.theme ?? 'light';
/** Somebody made up for a preview: what is shared or split shows nothing to a person alone. */
export const FRIEND = 'u_sample';
const PING = 4000, PATIENCE = 12_000;

/**
 * Where a component runs: a frame without an origin, a login, a network or storage. It can only ask, by messages; everything it
 * asks for is checked here and again by the gateway. Which component asks is known by the frame, never by what it says.
 */
export function Frame(props: Props) {
  const {chat, hash, componentId, manifest, items, preview = false, wide = false} = props, frame = useRef<HTMLIFrameElement>(null), now = useRef(props);
  const [round, setRound] = useState(0), [loaded, setLoaded] = useState(0), [trouble, setTrouble] = useState<{stuck: boolean; text: string} | null>(null), [look, setLook] = useState(theme);
  const sent = useRef(new Map<string, Item>()), heard = useRef(0), s = useStore();
  useEffect(() => { now.current = props; });
  const post = (message: object) => frame.current?.contentWindow?.postMessage(message, '*');
  useEffect(() => { const watch = new MutationObserver(() => setLook(theme())); watch.observe(document.documentElement, {attributes: true, attributeFilter: ['data-theme']}); return () => watch.disconnect(); }, []);

  // ---- what it is told
  const seen = manifest.permissions.includes('members') && chat ? inside(chat).map(m => m.id) : s.me ? [s.me.id] : [];
  const members = JSON.stringify([...seen.map(id => {
    const bot = chat?.bots[id], name = nameOf(s, id, chat);
    return {id, name, kind: bot ? 'bot' : 'user', ...(bot ? {path: SHAPES[bot.shape % SHAPES.length], color: COLORS[bot.color % COLORS.length]} : {hue: hueOf(name), letter: letterOf(name), avatar: id === s.me?.id ? s.me.avatar : s.people[id]?.avatar})};
  }), ...(preview && seen.filter(id => !chat?.bots[id]).length < 2 ? [{id: FRIEND, name: '朋友', kind: 'user', hue: hueOf('朋友'), letter: letterOf('朋友')}] : [])]);
  useEffect(() => {
    if (!loaded) return;
    const list = JSON.parse(members) as Array<{avatar?: string | null}>, tell = (members: unknown) => post({state: {me: useStore.getState().me?.id, members, theme: look, wide, preview}});
    let on = true;
    tell(list);
    if (list.some(m => m.avatar)) void Promise.all(list.map(async m => (m.avatar ? {...m, picture: await pictureOf(avatarUrl(m.avatar)!).catch(() => undefined)} : m))).then(full => { if (on) tell(full); });
    return () => { on = false; };
  }, [loaded, members, look, wide, preview]);
  const give = (fresh: boolean) => {
    const all = now.current.items, old = fresh ? new Map<string, Item>() : sent.current;
    const news = [...all.values()].filter(i => old.get(itemKey(i)) !== i), gone = [...old.values()].filter(i => !all.has(itemKey(i))).map(i => ({...i, deleted: true}));
    sent.current = new Map(all);
    if (fresh || news.length || gone.length) post({items: [...news, ...gone], fresh});
  };
  const given = useRef(0);
  useEffect(() => { if (loaded) { give(given.current !== loaded); given.current = loaded; } }, [loaded, items]);

  // ---- what it asks for
  useEffect(() => {
    const may = (what: string) => { if (!now.current.manifest.permissions.includes(what)) throw new Error('该插件未申请此权限'); };
    const form = (what: Omit<Form, 'done'>) => new Promise(done => { openPopup(<FormBox {...what} done={done} />); });
    const answer = async (what: string, args: Record<string, unknown>): Promise<unknown> => {
      const {chat, manifest, preview, items} = now.current;
      switch (what) {
        case 'write':
          try { return await now.current.write(args.edits as Edit[]); }
          catch (error) { give(true); notify((error as Error).message, {tone: 'danger'}); throw error; }
        case 'edit': {
          const name = String(args.collection), collection = Object.hasOwn(manifest.collections, name) ? manifest.collections[name] : undefined, old = typeof args.id === 'string' ? items.get(`${name} ${args.id}`) : undefined, fixed = args.values as object | undefined;
          if (!collection) throw new Error(`不支持的内容类型：${name}`);
          return form({
            title: `${old ? '修改' : '添加'}${collection.name || '一项'}`, fields: Object.fromEntries(Object.entries(collection.fields).filter(([, f]) => !f.hidden)), values: {...old?.body, ...fixed}, ok: old ? '保存' : '添加', chat, removable: Boolean(old),
            save: values => now.current.write([{collection: name, id: old?.id, fields: values === 'remove' ? null : old ? values : {...fixed, ...values}}]),
          });
        }
        case 'open': {
          const name = String(args.collection), collection = Object.hasOwn(manifest.collections, name) ? manifest.collections[name] : undefined;
          return collection?.tasks && now.current.open && !preview ? now.current.open(name, String(args.id)) : answer('edit', args);
        }
        case 'form': return form({title: String(args.title ?? ''), fields: args.fields as Form['fields'], values: (args.values ?? {}) as Form['values'], ok: String(args.ok ?? '确定'), chat});
        case 'confirm': return ask({title: String(args.title ?? '确定吗？'), body: args.text ? String(args.text) : undefined, yes: String(args.ok ?? '确定'), danger: Boolean(args.danger)});
        case 'toast': notify(String(args.text).slice(0, 100)); return null;
        case 'pick': {
          may('images');
          if (!chat || preview) { notify('预览中不支持添加图片'); return []; }
          const files = (await pickFiles({accept: PICTURES, many: Number(args.most) !== 1})).slice(0, Math.min(50, Number(args.most) || 20)), done: string[] = [];
          if (files.length > 1) notify(`正在上传 ${files.length} 张照片`);
          for (const file of files) await attempt(upload(chat.id, file).then(f => { done.push(f.id); }));
          return done;
        }
        case 'image': {
          if (!/^f_[0-9a-z]+$/i.test(String(args.id))) throw new Error('图片不存在');
          const r = await fetch(fileUrl(String(args.id)), {credentials: fetchCredentials(), headers: headers()});
          if (!r.ok) throw new Error('图片已不存在');
          return r.blob();
        }
        case 'view': {
          if (!Array.isArray(args.ids)) throw new Error('图片参数无效');
          const ids = args.ids.map(String).filter(id => /^f_[0-9a-z]+$/i.test(id));
          if (!ids.length) throw new Error('图片不存在');
          return viewPictures(ids.map(id => ({src: fileUrl(id), name: ''})), Number(args.at) || 0, true);
        }
        case 'say': {
          may('say');
          const text = String(args.text).slice(0, 2000);
          return Boolean(!preview && now.current.say && await ask({title: '发送到聊天？', body: text, yes: '发送', danger: false}) && await now.current.say(text));
        }
        case 'link':
          if (/^https?:\/\//.test(String(args.url)) && await ask({title: '打开网址？', body: String(args.url), yes: '打开', danger: false})) window.open(String(args.url), '_blank', 'noopener,noreferrer');
          return null;
        default: throw new Error(`不支持的接口：${what}`);
      }
    };
    const hear = (event: MessageEvent) => {
      const m = event.data;
      if (!frame.current || event.source !== frame.current.contentWindow || !m || typeof m !== 'object') return;
      heard.current = Date.now();
      if (m.loaded) setLoaded(n => n + 1);
      else if (m.pong) setTrouble(t => (t?.stuck ? null : t));
      else if (m.error) { setTrouble({stuck: false, text: String(m.error)}); now.current.onTrouble?.(String(m.error)); }
      else if (Array.isArray(m.bar)) now.current.onBar?.(m.bar.slice(0, 3).map((b: {icon: string; label: string}, press: number) => ({icon: String(b.icon), label: String(b.label), press: () => post({press})})));
      else if (typeof m.ask === 'string') answer(m.ask, m.args ?? {}).then(result => post({n: m.n, result}), error => post({n: m.n, failed: String(error?.message ?? error)}));
    };
    addEventListener('message', hear);
    return () => removeEventListener('message', hear);
  }, []);

  // ---- whether it still answers
  useEffect(() => {
    if (!loaded) return;
    heard.current = Date.now();
    let last = Date.now();
    const timer = setInterval(() => {
      const t = Date.now();
      if (document.hidden || t - last > PING * 2) heard.current = t;   // this page itself was asleep
      last = t;
      if (t - heard.current > PATIENCE) setTrouble(old => old ?? {stuck: true, text: '无响应'});
      post({ping: t});
    }, PING);
    return () => clearInterval(timer);
  }, [loaded, round]);
  const again = () => { setTrouble(null); setLoaded(0); given.current = 0; now.current.onBar?.([]); setRound(n => n + 1); };
  return (
    <div className="relative flex min-h-0 flex-1 flex-col">
      {trouble ? (
        <div className="flex flex-none flex-wrap items-center gap-2 px-4 pb-2"><span className="bad min-w-0 flex-1 text-[14px]">{trouble.stuck ? '插件无响应' : '插件运行出错'}</span>
          <Btn size="sm" onClick={again}>重新打开</Btn>{props.fix ? <Btn size="sm" kind="soft" onClick={() => props.fix!(trouble.stuck ? '打开后无响应，可能存在死循环' : trouble.text)}>由 Bot 修复</Btn> : null}</div>
      ) : null}
      <div className="relative min-h-0 flex-1 overflow-hidden">
        <iframe key={`${hash} ${round}`} ref={frame} title={manifest.name} src={gatewayUrl(`/component/${hash}${componentId ? `?c=${encodeURIComponent(componentId)}` : ''}#${theme()}`)} sandbox="allow-scripts" className="absolute inset-0 h-full w-full" style={{border: 0, colorScheme: look, background: 'transparent'}} />
      </div>
    </div>
  );
}
