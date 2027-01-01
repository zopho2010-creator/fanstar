import {useState} from 'react';
import {Shuffle} from 'lucide-react';
import {api} from '@/api';
import {MOTIONS} from '@/chat/waiting';
import {cn} from '@/lib/utils';
import type {Motion} from '@/protocol';
import {useLoad} from '@/lib/load';
import {Lines, type Report} from '@/pages/ServerPage';
import {useStore} from '@/sync/store';
import {pickOne} from '@/ui/edit';
import {BotFace} from '@/ui/Face';
import {Pending} from '@/ui/Pending';
import {Btn, Card, Label, Row, Toggle} from '@/ui/parts';
import {ask, attempt, notify, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {Head} from './parts';
import {useUsers} from './Users';

export function Settings() {
  const {data, error, reload} = useLoad<Report>('/server'), users = useUsers(), open = users.data?.invites_open;
  return (
    <>
      <Head title="设置" />
      <Pending of={{data, error, reload}} />
      <div className="w-full max-w-[620px]">
        <Card><Row s t="开放邀请" sub="每个链接限注册一人" right={open === undefined ? null : <Toggle on={open} label="开放邀请" onChange={on => attempt(api('PUT', '/settings/invites', {open: on})).then(async ok => { await users.reload(); return ok; })} />} /></Card>
        {data ? <><Speech chosen={data.speech} done={() => void reload()} /><Motions value={data.motion} /><Label>等待提示语</Label><Lines value={data.lines} save={lines => api('PUT', '/settings/lines', {lines})} /></> : null}
      </div>
    </>
  );
}
/** How a Bot moves while people wait for it, each shown as it is. */
function Motions({value}: {value: Motion}) {
  const [now, setNow] = useState(value);
  const choose = (next: Motion) => { if (next === now) return; setNow(next); void attempt(api('PUT', '/settings/motion', {motion: next})).then(ok => { if (!ok) setNow(now); }); };
  return (
    <>
      <Label>等待动作</Label>
      <div className="grid grid-cols-3 gap-2.5 sm:grid-cols-6">{MOTIONS.map(([key, name]) => (
        <button type="button" key={key} aria-pressed={key === now} className={cn('flex flex-col items-center gap-3 rounded-2xl pt-5 pb-3 text-[14px]', key === now && 'font-semibold')} style={{boxShadow: key === now ? '0 0 0 2px var(--tint)' : '0 0 0 1px var(--line)'}} onClick={() => choose(key)}>
          {key === 'any' ? <span className="grid size-11 place-items-center"><Shuffle className="size-6.5" strokeWidth={1.75} /></span> : <BotFace shape={1} color={4} mood="work" move={key} size={44} />}{name}
        </button>
      ))}</div>
    </>
  );
}
/** Services whose address nobody should have to look up, and a model of each that writes down speech. */
const SERVICES = [
  {name: '硅基流动', base_url: 'https://api.siliconflow.cn/v1', model: 'FunAudioLLM/SenseVoiceSmall'},
  {name: 'OpenAI', base_url: 'https://api.openai.com/v1', model: 'whisper-1'},
];
const OWN = '自定义', serviceOf = (at: string) => SERVICES.find(s => s.base_url === at)?.name ?? OWN;
/** The service that writes down the voice messages of everybody. */
function Speech({chosen, done}: {chosen: Report['speech']; done: () => void}) {
  const off = async () => {
    if (await ask({title: '关闭语音转文字？', body: '已保存的密钥会一并删除。', yes: '关闭'}) && await attempt(api('PUT', '/settings/speech', {service: null}), '已关闭')) { useStore.setState({speech: false}); done(); }
  };
  return (
    <>
      <Label>语音转文字</Label>
      <Card>
        <Row s chev t="转写服务" sub={chosen?.model ?? '对所有用户生效'} right={chosen ? serviceOf(chosen.base_url) : '未设置'} onClick={() => openPopup(<SpeechEdit old={chosen} done={done} />)} />
        {chosen ? <Row s t="关闭" onClick={() => void off()} /> : null}
      </Card>
    </>
  );
}
function SpeechEdit({old, done}: {old: Report['speech']; done: () => void}) {
  const [draft, setDraft] = useState(old ? {base_url: old.base_url, model: old.model} : {base_url: SERVICES[0].base_url, model: SERVICES[0].model}), [service, setService] = useState(old ? serviceOf(old.base_url) : SERVICES[0].name), [key, setKey] = useState('');
  const close = useClose(), [busy, run] = useBusy(), same = old?.base_url === draft.base_url.trim(), stays = Boolean(same && old?.key);
  const choose = () => pickOne({title: '选择服务商', value: service, list: [...SERVICES.map(s => ({value: s.name, name: s.name})), {value: OWN, name: OWN, sub: '兼容 OpenAI 语音转写接口的地址'}], done: name => { const s = SERVICES.find(x => x.name === name); setService(name); setKey(''); setDraft({base_url: s?.base_url ?? '', model: s?.model ?? ''}); }});
  const save = () => void run(async () => {
    let unsure: string | null = null;
    if (!await attempt(api<{unsure: string | null}>('PUT', '/settings/speech', {service: {base_url: draft.base_url.trim(), model: draft.model.trim(), ...(key || !stays ? {key} : {})}}).then(r => { unsure = r.unsure; }), undefined, '正在测试，可能需要半分钟…')) return;
    notify(unsure === null ? '测试通过，已保存' : `已保存。服务未接受测试录音，请发送语音确认：${unsure}`);
    useStore.setState({speech: true}); done(); close();
  });
  return (
    <Popup title="语音转文字" action={<Btn kind="main" disabled={!draft.base_url.trim() || !draft.model.trim() || busy} onClick={save}>保存</Btn>}>
      <div className="flex flex-col gap-2.5 pb-3">
        <Card><Row s chev t="服务商" right={service} onClick={choose} /></Card>
        {service === OWN ? <input className="field" value={draft.base_url} onChange={e => setDraft({...draft, base_url: e.target.value})} placeholder="地址，例如 https://api.example.com/v1" aria-label="地址" autoCapitalize="none" spellCheck={false} /> : null}
        <input className="field" type="password" value={key} onChange={e => setKey(e.target.value)} placeholder={stays ? '密钥，留空则不修改' : '密钥'} aria-label="密钥" autoComplete="new-password" />
        <input className="field" value={draft.model} onChange={e => setDraft({...draft, model: e.target.value})} placeholder="模型" aria-label="模型" autoCapitalize="none" spellCheck={false} maxLength={200} />
      </div>
    </Popup>
  );
}
