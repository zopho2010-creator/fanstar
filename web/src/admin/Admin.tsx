import {useEffect} from 'react';
import {Link, Navigate, Route, Routes, useLocation} from 'react-router-dom';
import {Activity, HardDrive, LayoutDashboard, MessageSquareWarning, MessagesSquare, Settings as Gear, Users as People} from 'lucide-react';
import {useLoad} from '@/lib/load';
import {cn} from '@/lib/utils';
import {Guard} from '@/ui/Guard';
import {Chats} from './Chats';
import {Feedback} from './Feedback';
import {Overview} from './Overview';
import {Runs} from './Runs';
import {Server} from './Server';
import {Settings} from './Settings';
import {Users} from './Users';

const PAGES = [['', LayoutDashboard, '概览'], ['/users', People, '用户'], ['/chats', MessagesSquare, '聊天'], ['/runs', Activity, '运行'], ['/feedback', MessageSquareWarning, '反馈'], ['/server', HardDrive, '服务器'], ['/settings', Gear, '设置']] as const;

/** The administrators' own pages: apart from the chat, mostly for looking. */
export default function Admin() {
  const {pathname} = useLocation(), {data, reload} = useLoad<{items: unknown[]}>('/admin/feedback'), kept = Boolean(useLoad<{kept: object | null}>('/admin/server').data?.kept), waiting = data?.items.length ?? 0, here = PAGES.findLast(p => pathname.startsWith(`/admin${p[0]}`))?.[0];
  useEffect(() => { void reload(); }, [pathname, reload]);
  return (
    <div className="flex h-full flex-col min-[900px]:flex-row">
      <nav className="flex flex-none gap-1 overflow-x-auto bg-panel p-2.5 pt-[calc(10px+env(safe-area-inset-top))] min-[900px]:w-[190px] min-[900px]:flex-col min-[900px]:pt-4" aria-label="管理后台">
        <b className="hidden px-2.5 pb-3 text-[16px] font-semibold min-[900px]:block">繁星后台</b>
        {PAGES.filter(p => p[0] !== '/server' || kept).map(([to, Icon, name]) => (
          <Link key={to} to={`/admin${to}`} aria-current={here === to ? 'page' : undefined} className={cn('flex min-h-10 flex-none items-center gap-2.5 rounded-xl px-2.5 text-[14px]', here === to ? 'bg-[var(--fill2)] font-medium' : 'text-ink2')}>
            <Icon className="i hidden! size-[18px]! min-[900px]:block!" />{name}{to === '/feedback' && waiting ? <span className="ml-auto text-[13px] tabular-nums">{waiting}</span> : null}
          </Link>
        ))}
      </nav>
      <main className="scrolls flex min-h-0 min-w-0 flex-1 flex-col gap-4 p-4 pb-[calc(16px+env(safe-area-inset-bottom))] min-[900px]:p-6">
        <Guard at={pathname}>
          <Routes>
            <Route path="/admin" element={<Overview />} /><Route path="/admin/users/:id?" element={<Users />} /><Route path="/admin/chats" element={<Chats />} /><Route path="/admin/runs" element={<Runs />} />
            <Route path="/admin/feedback/:id?" element={<Feedback />} /><Route path="/admin/server" element={<Server />} /><Route path="/admin/settings" element={<Settings />} /><Route path="*" element={<Navigate to="/admin" replace />} />
          </Routes>
        </Guard>
      </main>
    </div>
  );
}
