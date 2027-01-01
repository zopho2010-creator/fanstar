import {api, stickerUrl, useAuthMedia} from '@/api';
import {pickFiles} from '@/device';
import {useLoad} from '@/lib/load';
import type {FilePart} from '@/protocol';
import {send} from '@/sync/outbox';
import {Pending} from '@/ui/Pending';
import {Btn, Empty, Removable} from '@/ui/parts';
import {attempt, openPopup, Popup, useBusy, useClose} from '@/ui/popups';
import {upload} from './attachments';

export const openStickers = (chat: string) => { openPopup(<Stickers chat={chat} />); };
export const keepSticker = (file_id: string) => void attempt(api('POST', '/stickers', {file_id}), '已添加到表情');

function StickerImg({id}: {id: string}) {
  const src = useAuthMedia(stickerUrl(id));
  return <img className="pic aspect-square w-full object-contain!" src={src ?? undefined} alt="" />;
}

/** My own pictures to send again. */
function Stickers({chat}: {chat: string}) {
  const {data, error, reload} = useLoad<{items: Array<{id: string}>}>('/stickers'), close = useClose(), [busy, run] = useBusy();
  const use = (id: string) => run(() => attempt(api<FilePart>('POST', `/stickers/${id}/use`, {chat_id: chat}).then(file => { send({chat, text: '', mentions: [], files: [file]}); close(); })));
  const add = () => run(async () => {
    const [file] = await pickFiles({accept: 'image/*', many: false});
    if (file && await attempt(upload(chat, file).then(part => api('POST', '/stickers', {file_id: part.id})))) await reload();
  });
  return (
    <Popup title="表情">
      <div className="grid grid-cols-4 gap-2 pb-3">
        {data?.items.map(({id}) => (
          <Removable key={id} label="删除表情" onRemove={() => void attempt(api('DELETE', `/stickers/${id}`)).then(reload)}><button type="button" aria-label="发送表情" disabled={busy} onClick={() => void use(id)}><StickerImg id={id} /></button></Removable>
        ))}
      </div>
      {data && !data.items.length ? <Empty>暂无表情。长按聊天中的图片可添加</Empty> : <Pending of={{data, error, reload}} />}
      <Btn wide disabled={busy} onClick={() => void add()}>添加图片</Btn>
    </Popup>
  );
}
