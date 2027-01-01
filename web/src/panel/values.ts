import {api} from '@/api';
import {saveBlob} from '@/ui/save';
import {attempt, notify} from '@/ui/popups';
import type {Change, Collection, Field, Fields, Item, Manifest} from '@/protocol';
import {nameOf, type S} from '@/sync/select';
import type {Chat} from '@/sync/store';
import {moment} from '@/lib/time';

export const changeText = (c: Pick<Change, 'added' | 'changed' | 'removed'>) => [c.added ? `新增 ${c.added} 项` : '', c.changed ? `修改 ${c.changed} 项` : '', c.removed ? `删除 ${c.removed} 项` : ''].filter(Boolean).join('，');
export async function undoChanges(changes: string[]) {
  await attempt(api<{left: number}>('POST', '/changes/undo', {changes}).then(({left}) => notify(left ? `已撤销，其中 ${left} 项因后续有修改而保留` : '已撤销', {tone: 'good'})));
}

export const inOrder = (fields: Record<string, Field>) => Object.entries(fields).sort((a, b) => (a[1].pos ?? 0) - (b[1].pos ?? 0));
/** One field of an item in words. */
export function valueText(field: Field | undefined, value: unknown, s: S, chat?: Chat, exact = false): string {
  if (value === undefined || value === null || value === '') return '';
  switch (field?.type) {
    case 'bool': return value ? '是' : '否';
    case 'choice': return field.choices?.find(c => c.id === value)?.name ?? String(value);
    case 'member': return nameOf(s, String(value), chat);
    case 'moment': return exact ? new Date(value as number).toLocaleString('zh-CN', {hour12: false}) : moment(value as number);
    case 'image': return '1 张图片';
    case 'images': return `${(value as unknown[]).length} 张图片`;
    case 'texts': return (value as string[]).join('、');
    case 'number': return `${value}${!exact && field.unit ? ` ${field.unit}` : ''}`;
    default: return String(value);
  }
}
export const titleOf = (collection: Collection | undefined, body: Fields | null | undefined) => String((collection && body?.[collection.title]) || collection?.name || '一项');

/** For a spreadsheet: one file for each kind of contents. A cell never begins like a formula. */
export function exportItems(name: string, {manifest, items}: {manifest: Manifest; items: Map<string, Item>}, s: S, chat: Chat) {
  const cell = (text: string, plain = false) => `"${(!plain && /^[=+\-@\t\r]/.test(text) ? `'${text}` : text).replaceAll('"', '""')}"`;
  let files = 0;
  for (const [id, c] of Object.entries(manifest.collections)) {
    const rows = [...items.values()].filter(i => i.collection === id), fields = inOrder(c.fields);
    if (!rows.length) continue;
    const lines = [[...fields.map(([k, f]) => cell(f.name || k)), cell('添加人'), cell('时间')], ...rows.map(i => [...fields.map(([k, f]) => cell(valueText(f, i.body[k], s, chat, true), f.type === 'number')), cell(nameOf(s, i.by_id, chat)), cell(new Date(i.created_at).toLocaleString('zh-CN', {hour12: false}))])];
    download(`${name}${Object.keys(manifest.collections).length > 1 ? ` ${c.name || id}` : ''}.csv`, new Blob([`﻿${lines.map(l => l.join(',')).join('\r\n')}`], {type: 'text/csv'}));
    files++;
  }
  if (!files) notify('暂无内容');
}
export const download = (name: string, blob: Blob) => void saveBlob(blob, name);
