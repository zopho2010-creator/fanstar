import {lazy, Suspense, useEffect} from 'react';
import {Navigate, Route, Routes, useLocation} from 'react-router-dom';
import {Login} from '@/pages/Login';
import {Outdated} from '@/pages/Outdated';
import {startSync} from '@/sync/stream';
import {useStore} from '@/sync/store';
import {Guard} from '@/ui/Guard';
import {StarRing} from '@/ui/Mark';
import {PopupHost, ToastHost} from '@/ui/popups';
import {Opener, Shell} from './Shell';

const Join = lazy(() => import('@/pages/Join')), Admin = lazy(() => import('@/admin/Admin')), Download = lazy(() => import('@/pages/Download')), Setup = lazy(() => import('@/pages/Setup'));

export function App() {
  return (
    <>
      <Guard><Suspense>
        <Routes>
          <Route path="/join/:code?" element={<Join />} />
          <Route path="/download" element={<Download />} />
          <Route path="/setup" element={<Setup />} />
          <Route path="*" element={<Gate />} />
        </Routes>
      </Suspense></Guard>
      <PopupHost />
      <ToastHost />
    </>
  );
}

function Gate() {
  const outdated = useStore(s => s.outdated), signedOut = useStore(s => s.signedOut), known = useStore(s => s.ready && Boolean(s.me)), admin = useStore(s => s.me?.role === 'admin'), back = /^\/admin(\/|$)/.test(useLocation().pathname);
  useEffect(startSync, []);
  if (outdated) return <Outdated />;
  if (signedOut) return <Login />;
  if (!known) return <div className="grid h-full place-items-center"><StarRing size={96} label="正在连接繁星" /></div>;
  return <><Opener />{!back ? <Shell /> : admin ? <Admin /> : <Navigate to="/" replace />}</>;
}
