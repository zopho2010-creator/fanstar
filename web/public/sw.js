// Only notifications: the pages themselves always come from the server, so an old one can never get stuck here.
self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', event => event.waitUntil(self.clients.claim()));

self.addEventListener('push', event => {
  let note = {};
  try { note = event.data.json(); } catch { /* shown without details */ }
  event.waitUntil(self.registration.showNotification(note.title || '繁星', {body: note.text || '', tag: note.tag, renotify: Boolean(note.tag), icon: '/icon-180.png', data: {open: note.open}}));
});

self.addEventListener('notificationclick', event => {
  event.notification.close();
  const path = String((event.notification.data || {}).open || '/'), open = path.startsWith('/') && !path.startsWith('//') ? path : '/';
  event.waitUntil((async () => {
    const pages = await self.clients.matchAll({type: 'window', includeUncontrolled: true}), page = pages.find(p => p.focused) || pages[0];
    if (!page) { await self.clients.openWindow(open); return; }
    page.postMessage({open});
    await page.focus();
  })());
});
