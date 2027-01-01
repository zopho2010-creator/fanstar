import {Archive, Bell, Blocks, BookMarked, BotMessageSquare, Cloud, Download, LayoutDashboard, MessageSquareWarning, Monitor, ShieldCheck, SunMoon, UserRound, type LucideIcon} from 'lucide-react';
import type {S} from '@/sync/select';

// Every setting by its name, so that the search finds it.

export interface Setting { name: string; at: string; to: string; icon: LucideIcon }
/** `also`: other words somebody may look for. `browser`: only there, not in an app or a client. */
const FIXED: Array<Setting & {also?: string; admin?: boolean; browser?: boolean}> = [
  {name: '昵称', at: '个人资料', to: '/me/profile', icon: UserRound, also: '名字 改名 头像'},
  {name: '个人简介', at: '个人资料', to: '/me/profile', icon: UserRound, also: '介绍 签名'},
  {name: '留言助手', at: '我', to: '/me/assistant', icon: BotMessageSquare, also: '留言 近况 接待 代答'},
  {name: '称呼', at: '个人资料', to: '/me/profile', icon: UserRound},
  {name: '个人偏好', at: '个人资料', to: '/me/profile', icon: UserRound, also: '习惯 关于我'},
  {name: '账户名', at: '账户与安全', to: '/me/account', icon: ShieldCheck, also: '账号 用户名'},
  {name: '修改密码', at: '账户与安全', to: '/me/account', icon: ShieldCheck},
  {name: '登录设备', at: '账户与安全', to: '/me/account/logins', icon: ShieldCheck},
  {name: '数据导出', at: '账户与安全', to: '/me/account/export', icon: ShieldCheck, also: '备份 下载'},
  {name: '退出登录', at: '账户与安全', to: '/me/account', icon: ShieldCheck},
  {name: '注销账户', at: '账户与安全', to: '/me/account', icon: ShieldCheck, also: '账号 删除'},
  {name: '本设备通知', at: '通知', to: '/me/notifications', icon: Bell, also: '推送 提醒 消息'},
  {name: '外观', at: '我', to: '/me/look', icon: SunMoon, also: '主题 深色 黑夜 白天'},
  {name: '字号', at: '外观', to: '/me/look', icon: SunMoon, also: '字体大小'},
  {name: '记忆', at: '我', to: '/me/memory', icon: BookMarked},
  {name: '能力包', at: '我', to: '/me/abilities', icon: Blocks, also: 'Skill MCP 能力'},
  {name: '模型 API', at: '我', to: '/me/apis', icon: Cloud, also: '密钥 余额 模型'},
  {name: '添加电脑', at: '电脑', to: '/me/machines/new', icon: Monitor},
  {name: '已归档的 Bot', at: '通讯录', to: '/contacts/archived', icon: Archive},
  {name: '下载客户端', at: '我', to: '/download', icon: Download, browser: true, also: 'Windows 安卓 iPhone APP 安装'},
  {name: '意见反馈', at: '我', to: '/me/feedback', icon: MessageSquareWarning, also: '问题 建议'},
  {name: '管理后台', at: '管理员', to: '/admin', icon: LayoutDashboard, admin: true, also: '用户 运行情况 服务器 邀请'},
];
export function findSettings(s: Pick<S, 'me' | 'machines'>, words: string[], browser = true): Setting[] {
  if (!words.length) return [];
  const own = Object.values(s.machines).filter(m => !m.removed).flatMap(m => [
    {name: '自动更新', at: `电脑，${m.name}`, to: '/me/machines', icon: Monitor, also: '升级'},
    ...(/^win/i.test(m.platform) ? [{name: '防止睡眠', at: `电脑，${m.name}`, to: '/me/machines', icon: Monitor, also: '休眠 保活'}] : []),
    ...(m.screen ? [{name: '关闭屏幕', at: `电脑，${m.name}`, to: '/me/machines', icon: Monitor, also: '黑屏'}] : []),
  ]);
  return [...FIXED.filter(x => (!x.admin || s.me?.role === 'admin') && (!x.browser || browser)), ...own].filter(x => { const text = `${x.name} ${x.also ?? ''}`.toLocaleLowerCase(); return words.every(word => text.includes(word)); });
}
