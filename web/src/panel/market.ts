import {api, ApiError} from '@/api';
import {pickFiles} from '@/device';
import {ask, notify, progress} from '@/ui/popups';
import {PERMITS} from './library';

export interface MarketCategory { id: string; name: string }
export interface MarketShot { id: string; mime?: string; size?: number; url: string }
export interface MarketListing {
  component_id: string;
  version: number;
  latest_version?: number;
  category: string;
  state: 'listed' | 'unlisted';
  summary: string;
  listed_at?: number;
  updated_at?: number;
  unlisted_at?: number | null;
  name: string;
  icon: string;
  color: number;
  about: string;
  license: string;
  permissions: string[];
  hosts: string[];
  news?: string;
  hash?: string;
  author_id?: string | null;
  author_name: string | null;
  origin_author?: string | null;
  origin_source?: string | null;
  disabled: boolean;
  disabled_reason: string | null;
  user_count: number;
  chat_count: number;
  in_library: boolean;
  installed_version?: number | null;
  shots: MarketShot[];
}
export interface ExternalIndex { id: string; url: string; name: string; added_by?: string; created_at?: number }
export interface IndexEntry {
  id: string;
  version: number;
  name: string;
  icon: string;
  color: number;
  category: string;
  about?: string;
  summary?: string;
  author?: string;
  license?: string;
  permissions?: string[];
  hosts?: string[];
  users?: number;
  url: string;
}
export interface MarketReport {
  id: string;
  component_id: string;
  name: string | null;
  author_id?: string | null;
  author_name?: string | null;
  reporter_id?: string;
  reporter_name: string | null;
  reason: string;
  detail: string;
  state: 'open' | 'dismissed' | 'actioned';
  resolution?: string | null;
  handled_by?: string | null;
  created_at?: number;
  handled_at?: number | null;
  disabled: boolean;
  disabled_reason?: string | null;
  listed_state?: 'listed' | 'unlisted' | null;
}

export const REPORT_REASONS = [
  {id: 'malicious', label: '恶意代码'},
  {id: 'privacy', label: '侵犯隐私'},
  {id: 'spam', label: '垃圾信息'},
  {id: 'copyright', label: '版权问题'},
  {id: 'broken', label: '严重故障'},
  {id: 'other', label: '其他原因'},
] as const;

export const REPORT_REASON_LABEL: Record<string, string> = Object.fromEntries(REPORT_REASONS.map(r => [r.id, r.label]));

export const SHOT_ACCEPT = 'image/png,image/jpeg,image/webp,image/gif,image/avif';
const ALLOWED_SHOT_MIMES = new Set(['image/png', 'image/jpeg', 'image/webp', 'image/gif', 'image/avif']);

export function guessImageMime(file: File): string {
  if (ALLOWED_SHOT_MIMES.has(file.type)) return file.type;
  const lower = file.name.toLowerCase();
  if (lower.endsWith('.png')) return 'image/png';
  if (lower.endsWith('.jpg') || lower.endsWith('.jpeg')) return 'image/jpeg';
  if (lower.endsWith('.webp')) return 'image/webp';
  if (lower.endsWith('.gif')) return 'image/gif';
  if (lower.endsWith('.avif')) return 'image/avif';
  return file.type || 'application/octet-stream';
}

export function permitLabels(permissions: string[] = [], hosts: string[] = []): string[] {
  return [
    ...permissions.map(p => PERMITS[p]?.[0] ?? p),
    ...hosts.map(h => `从 ${h} 读取内容`),
  ];
}

export function parsePermissionsChanged(error: unknown): {added_permissions: string[]; added_hosts: string[]} | null {
  if (!(error instanceof ApiError) || error.status !== 409 || error.code !== 'permissions_changed') return null;
  try {
    const parsed = JSON.parse(error.detail || '{}') as {added_permissions?: unknown; added_hosts?: unknown};
    return {
      added_permissions: Array.isArray(parsed.added_permissions) ? parsed.added_permissions.map(String) : [],
      added_hosts: Array.isArray(parsed.added_hosts) ? parsed.added_hosts.map(String) : [],
    };
  } catch {
    return {added_permissions: [], added_hosts: []};
  }
}

/** Calls `PUT /components/{id}/keep`, prompting on `409 permissions_changed` and resending with confirmation. */
export async function keepWithConfirm(id: string, version: number, options?: {from?: string; doneText?: string}): Promise<boolean> {
  const send = (confirm_permissions: boolean) => api('PUT', `/components/${id}/keep`, {
    version,
    from: options?.from,
    confirm_permissions,
  });
  try {
    await send(false);
    if (options?.doneText) notify(options.doneText, {tone: 'good'});
    return true;
  } catch (error) {
    const added = parsePermissionsChanged(error);
    if (!added) {
      notify(error instanceof ApiError ? error.message : '操作失败，请重试', {tone: 'danger'});
      return false;
    }
    const labels = permitLabels(added.added_permissions, added.added_hosts);
    const yes = await ask({
      title: '新版本需要更多权限',
      body: labels.length ? `新增：${labels.join('、')}` : '请确认新版本的权限变更。',
      yes: '同意并添加',
      danger: false,
    });
    if (!yes) return false;
    try {
      await send(true);
      if (options?.doneText) notify(options.doneText, {tone: 'good'});
      return true;
    } catch (retryError) {
      notify(retryError instanceof ApiError ? retryError.message : '操作失败，请重试', {tone: 'danger'});
      return false;
    }
  }
}

/** Pick a local `.json`/`.fan` component file and import it via `POST /components`. Returns the new component id. */
export async function importComponentFile(): Promise<string | null> {
  const [file] = await pickFiles({accept: '.json,.fan', many: false});
  if (!file) return null;
  const notice = progress(`正在导入 ${file.name}…`);
  try {
    let content: unknown;
    try { content = JSON.parse(await file.text()); } catch { throw new ApiError('不是有效的插件文件', 422, 'bad_component'); }
    const {id} = await api<{id: string}>('POST', '/components', content);
    notify('导入成功', {tone: 'good'});
    return id;
  } catch (error) {
    notify(error instanceof ApiError ? error.message : '导入失败，请重试', {tone: 'danger'});
    return null;
  } finally {
    notice.close();
  }
}
