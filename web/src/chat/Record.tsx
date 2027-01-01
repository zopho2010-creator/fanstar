import {ChevronRight, Copy, Download, Forward} from 'lucide-react';
import {fileUrl} from '@/api';
import {copy} from '@/lib/clipboard';
import {since, time} from '@/lib/time';
import type {FilePart, Message, RecordItem, RecordPart} from '@/protocol';
import {partsText, recordLines, unmarked} from '@/sync/select';
import {useStore, type Chat} from '@/sync/store';
import {BotFace, PersonFace} from '@/ui/Face';
import {HoldMenu, openPopup, Popup, type Item} from '@/ui/popups';
import {download} from '@/ui/save';
import {Written} from './BotMessage';
import {Cards, Words} from './cards';
import {Files, isPicture} from './files';
import {forwardItem} from './forward';

// Several messages passed on together: one card in the chat, and all of them when it is opened.

export function RecordCard({chat, record, message}: {chat: Chat; record: RecordPart; message: Message}) {
  const lines = useStore(s => recordLines(s, {...record, items: record.items.slice(0, 3)}).map(unmarked).join('\n')).split('\n');
  return (
    <button type="button" className="card block! p-0! w-[280px] max-w-full text-left" aria-label={record.title} onClick={() => openPopup(<Opened chat={chat} record={record} message={message} />)}>
      <span className="block px-4 pt-3 pb-2.5"><span className="block text-[15px] font-semibold wrap-anywhere">{record.title}</span>
        {lines.map((line, k) => <span key={k} className="dim block truncate text-[13px] leading-[1.65]">{line}</span>)}</span>
      <span className="dim flex items-center justify-between border-t border-line px-4 py-2 text-[13px]">{record.items.length} 条<ChevronRight className="i size-4!" /></span>
    </button>
  );
}

const day = (at: number) => new Date(at).toDateString();
function Opened({chat, record, message}: {chat: Chat; record: RecordPart; message: Message}) {
  return (
    <Popup title="聊天记录" width={560}>
      <div className="flex flex-col gap-4 pb-4 select-text">
        {record.items.map((item, k) => (
          <div key={k} className="contents">
            {k && day(record.items[k - 1].at) === day(item.at) ? null : <div className="dim text-[13px]">{since(item.at)}</div>}
            <HoldMenu items={held => menu(item, held, message.id, k)} of={at => at.closest<HTMLElement>('[data-hold]')?.dataset.hold ?? 'said'}><One chat={chat} item={item} from={message.sender_id} /></HoldMenu>
          </div>
        ))}
      </div>
    </Popup>
  );
}
function One({chat, item: {from, at, parts}, from: sender}: {chat: Chat; item: RecordItem; from?: string}) {
  return (
    <div className="flex items-start gap-2.5">
      {from.bot ? <BotFace {...from.bot} size={32} still /> : <PersonFace name={from.name} avatar={from.avatar} size={32} />}
      <div className="flex min-w-0 flex-1 flex-col items-start gap-1.5">
        <div className="dim flex w-full justify-between gap-3 text-[13px]"><span className="truncate">{from.name}</span><span className="flex-none">{time(new Date(at))}</span></div>
        {parts.map((p, k) => (p.kind !== 'text' ? null : from.bot ? <Written key={k} text={p.text} /> : <div key={k} className="say whitespace-pre-wrap wrap-anywhere"><Words chat={chat} text={p.text} from="" /></div>))}
        <Cards parts={parts} chat={chat} from={sender} />
        <Files parts={parts} />
      </div>
    </div>
  );
}
function menu(item: RecordItem, held: string, message: string, place: number): Item[] {
  const file = item.parts.find((p): p is FilePart => p.kind === 'file' && p.id === held), text = item.parts.flatMap(p => ((p.kind === 'text' || p.kind === 'file') && p.text ? [p.text] : [])).join('\n\n');
  const said = document.getSelection()?.toString().trim();
  return [
    file ? {icon: Download, label: isPicture(file.mime) ? '保存图片' : '下载', on: () => void download(fileUrl(file.id, file.held ? 'full' : undefined), file.name)}
      : text ? {icon: Copy, label: said ? '复制选中的文字' : '复制', on: () => void copy(said || text)} : null,
    {icon: Forward, label: '转发', on: () => forwardItem(message, place, unmarked(partsText(useStore.getState(), item.parts)))},
  ];
}
