import {lazy, Suspense, useEffect} from 'react';
import {Link, Navigate, Route, Routes, useLocation, useNavigate} from 'react-router-dom';
import {CircleUserRound, LayoutGrid, MessageCircle, Monitor, Users} from 'lucide-react';
import {ChatPage} from '@/chat/ChatPage';
import {closePictures, useViewer} from '@/ui/viewer';
import {refreshPush} from '@/device/push';
import {touch} from '@/device';
import {hasBackLayers} from '@/lib/backLayerStack';
import {useIsDesktop} from '@/lib/media';
import {ChatList} from '@/pages/ChatList';
import {Components} from '@/pages/Components';
import {Contacts} from '@/pages/Contacts';
import {MachineList} from '@/pages/MachineList';
import {MeList} from '@/pages/MeList';
import {openSearch} from '@/pages/Search';
import {pendingRequests, useUnread} from '@/sync/select';
import {useStore} from '@/sync/store';
import {PersonFace} from '@/ui/Face';
import {Mark, StarRing} from '@/ui/Mark';
import {Pending} from '@/ui/Pending';
import {Badge} from '@/ui/parts';
import {notify} from '@/ui/popups';
import {Guard} from '@/ui/Guard';
import {useUpdate, watchUpdates} from '@/device/update';
import {offerUpdate} from '@/pages/Update';
import {usePresence} from './presence';
import {useBackKey} from './useBackKey';

const Viewer = lazy(() => import('@/chat/Viewer'));
const Waiting = lazy(() => import('@/pages/Waiting')), Today = lazy(() => import('@/pages/Today')), Archived = lazy(() => import('@/pages/Archived')), Info = lazy(() => import('@/chat/InfoPage'));
const Changes = lazy(() => import('@/chat/ChangesPage'));
const GroupBot = lazy(() => import('@/chat/GroupBotPage')), GroupSettings = lazy(() => import('@/chat/GroupSettingsPage'));
const NewFriends = lazy(() => import('@/pages/NewFriends')), Groups = lazy(() => import('@/pages/Groups')), AddFriend = lazy(() => import('@/pages/AddFriend'));
const PersonPage = lazy(() => import('@/pages/PersonPage')), BotPage = lazy(() => import('@/pages/BotPage')), BotTopics = lazy(() => import('@/pages/BotTopics'));
const DeskPage = lazy(() => import('@/panel/DeskPage')), TaskPage = lazy(() => import('@/panel/TaskPage')), DraftPage = lazy(() => import('@/panel/DraftPage')), Placement = lazy(() => import('@/panel/PlacementPage')), PlacementPast = lazy(() => import('@/panel/PlacementPage').then(m => ({default: m.PlacementHistory}))), ComponentPage = lazy(() => import('@/pages/ComponentPage')), MarketPage = lazy(() => import('@/pages/MarketPage'));
const memory = () => import('@/memory/MemoryPages'), MyMemory = lazy(() => memory().then(m => ({default: m.MyMemory}))), BotMemory = lazy(() => memory().then(m => ({default: m.BotMemory}))), PartMemory = lazy(() => memory().then(m => ({default: m.PartMemory})));
const StartPages = lazy(() => import('@/pages/start/StartPages')), BotAdvanced = lazy(() => import('@/pages/BotAdvanced'));
const Library = lazy(() => import('@/library/LibraryPage')), BotLibrary = lazy(() => import('@/library/BotLibrary'));
const scanning = () => import('@/pages/ScanPages'), Scan = lazy(() => scanning().then(m => ({default: m.Scan}))), AllowLogin = lazy(() => scanning().then(m => ({default: m.AllowLogin})));
const Me = lazy(() => import('@/pages/MePages')), Machines = lazy(() => import('@/pages/MachinePages')), Apis = lazy(() => import('@/pages/ApiPages'));

const TABS = [['/', MessageCircle, '聊天'], ['/contacts', Users, '通讯录'], ['/components', LayoutGrid, '插件'], ['/me', CircleUserRound, '我']] as const;
/** Computers have room for one more, apart from the others. On phones it is the first row of “我”. */
const MACHINES = '/me/machines', RAIL = [...TABS.slice(0, 3), [MACHINES, Monitor, '电脑'], TABS[3]] as const;
const sectionOf = (path: string, desktop: boolean) => (desktop && path.startsWith(MACHINES) ? MACHINES : /^\/(contacts|person|bot)/.test(path) ? '/contacts' : path.startsWith('/components') ? '/components' : path.startsWith('/me') ? '/me' : '/');

/** On computers the entries, the list of this section and what is open stand side by side. A phone shows one of the two. */
export function Shell() {
  const {pathname} = useLocation(), desktop = useIsDesktop(), section = sectionOf(pathname, desktop), root = pathname === section, looked = useViewer(v => v.list.length > 0);
  useBackKey(!desktop || touch());
  usePresence(pathname);
  useEffect(() => { void refreshPush().catch(() => {}); return watchUpdates(offerUpdate); }, []);
  useEffect(() => {
    const key = (e: KeyboardEvent) => { if (e.key.toLowerCase() === 'k' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); if (!hasBackLayers()) openSearch(); } };
    addEventListener('keydown', key);
    return () => removeEventListener('keydown', key);
  }, []);
  const list = <div className="side"><Guard at={section}>{section === '/' ? <ChatList /> : section === '/contacts' ? <Contacts /> : section === '/components' ? <Components /> : section === MACHINES ? <MachineList /> : <MeList />}</Guard>{desktop ? null : <Entries section={section} />}</div>;
  return (
    <div className="shell">
      {desktop ? <Entries section={section} rail /> : null}
      {looked ? <Guard instead={<NoViewer />}><Suspense fallback={<div className="late fixed inset-0 z-50 grid place-items-center bg-black/90 text-white" onClick={closePictures}><StarRing size={44} /></div>}><Viewer /></Suspense></Guard> : null}
      {desktop || root ? list : null}
      {desktop || !root ? <main className="body"><Guard at={pathname}><Suspense fallback={<Pending of={{}} />}><Opened /></Suspense></Guard></main> : null}
    </div>
  );
}

/** Where one can go: a column at the left on computers, a row at the bottom on phones. */
function Entries({section, rail}: {section: string; rail?: boolean}) {
  const me = useStore(s => s.me), unread = useUnread(), requests = useStore(pendingRequests), newer = useUpdate(u => u.offer !== null);
  return (
    <nav className={rail ? 'rail' : 'tabs'}>
      {(rail ? RAIL : TABS).map(([to, Icon, name]) => (
        <Link key={to} to={to} className={to === MACHINES ? 'low' : undefined} replace={section !== '/'} aria-current={section === to ? 'page' : undefined}>{rail && me && to === '/me' ? <PersonFace name={me.name} avatar={me.avatar} size={30} /> : <Icon className="i" />}{name}<Badge n={to === '/' ? unread : to === '/contacts' ? requests : 0} />{newer && to === '/me' ? <i className="dot" /> : null}</Link>
      ))}
    </nav>
  );
}

/** The viewer itself did not come, as in a page from before an update. */
function NoViewer() {
  useEffect(() => { closePictures(); notify('图片无法打开', {tone: 'danger', action: {label: '重新加载', on: () => location.reload()}}); }, []);
  return null;
}
function Opened() {
  return (
    <Routes>
      <Route path="/chat/:id" element={<ChatPage />} />
      <Route path="/chat/:id/info" element={<Info />} />
      <Route path="/chat/:id/settings" element={<GroupSettings />} />
      <Route path="/chat/:id/bot/:bot" element={<GroupBot />} />
      <Route path="/chat/:id/changes/:bot" element={<Changes />} />
      <Route path="/chat/:id/bot/:bot/memory" element={<PartMemory />} />
      <Route path="/chat/:id/desk" element={<DeskPage />} />
      <Route path="/chat/:id/c/:placement" element={<Placement />} />
      <Route path="/chat/:id/c/:placement/history" element={<PlacementPast />} />
      <Route path="/chat/:id/c/:placement/i/:item" element={<TaskPage />} />
      <Route path="/chat/:id/d/:draft" element={<DraftPage />} />
      <Route path="/components/market" element={<MarketPage />} />
      <Route path="/components/:id" element={<ComponentPage />} />
      <Route path="/waiting" element={<Waiting />} />
      <Route path="/contacts/archived" element={<Archived />} />
      <Route path="/contacts/new" element={<NewFriends />} />
      <Route path="/contacts/groups" element={<Groups />} />
      <Route path="/contacts/add" element={<AddFriend />} />
      <Route path="/person/:id" element={<PersonPage />} />
      <Route path="/bot/:id" element={<BotPage />} />
      <Route path="/bot/:id/advanced" element={<BotAdvanced />} />
      <Route path="/bot/:id/memory" element={<BotMemory />} />
      <Route path="/bot/:id/topics" element={<BotTopics />} />
      <Route path="/me/memory" element={<MyMemory />} />
      <Route path="/bot/:id/abilities/*" element={<BotLibrary />} />
      <Route path="/me/abilities/*" element={<Library />} />
      <Route path="/scan" element={<Scan />} />
      <Route path="/scan/:code" element={<AllowLogin />} />
      <Route path="/me/machines/*" element={<Machines />} />
      <Route path="/me/apis/*" element={<Apis />} />
      <Route path="/start/*" element={<StartPages />} />
      <Route path="/me/*" element={<Me />} />
      <Route path="/" element={<Today />} />
      {['/contacts', '/components', '/me'].map(path => <Route key={path} path={path} element={<div className="grid h-full place-items-center" style={{color: 'var(--fill2)'}}><Mark width={160} /></div>} />)}
      <Route path="*" element={<Navigate to="/" replace />} />
    </Routes>
  );
}

/** A tapped notification opens its page in the app that is already there. */
export function Opener() {
  const go = useNavigate();
  useEffect(() => {
    const told = (event: MessageEvent) => { if (typeof event.data?.open === 'string' && event.data.open.startsWith('/')) go(event.data.open); };
    navigator.serviceWorker?.addEventListener('message', told);
    return () => navigator.serviceWorker?.removeEventListener('message', told);
  }, [go]);
  return null;
}
