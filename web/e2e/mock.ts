import type {Page} from '@playwright/test';
import type {News} from '../src/protocol';
import {handleAdmin} from './mocks/admin';
import {DIRECT_BOB_CHAT, DIRECT_BOT_CHAT, GROUP_CHAT, handleChats} from './mocks/chats';
import {GLOBAL_LINES, json, sse, type MockRequest} from './mocks/helpers';
import {handleMarket} from './mocks/market';
import {handleMemory} from './mocks/memory';
import {handleMisc} from './mocks/misc';
import {handleAccount, USER_NEWS} from './mocks/user';

const HANDLERS = [handleAdmin, handleChats, handleMemory, handleMisc, handleMarket, handleAccount];

export async function installMocks(page: Page, theme: 'light' | 'dark', more: News[] = []) {
  const unmocked: string[] = [];

  await page.addInitScript(mode => {
    try {
      localStorage.setItem('fan-look', mode);
    } catch {
      // ignore storage errors
    }
    // Ensure the composer microphone button is rendered deterministically for E2E checks.
    if (typeof (window as unknown as {MediaRecorder?: unknown}).MediaRecorder === 'undefined') {
      (window as unknown as {MediaRecorder: unknown}).MediaRecorder = class MockMediaRecorder {};
    }
    if (!navigator.mediaDevices) {
      Object.defineProperty(navigator, 'mediaDevices', {
        configurable: true,
        value: {getUserMedia: () => Promise.reject(new Error('mock'))},
      });
    }
  }, theme);

  await page.route('**/api/**', async route => {
    const req = route.request();
    const url = new URL(req.url());
    const path = url.pathname.replace(/^\/api/, '');
    const method = req.method();

    if (path === '/stream' && method === 'POST') {
      const body = (req.postDataJSON?.() ?? {}) as {user?: number};
      const ready: News = {type: 'ready', lines: GLOBAL_LINES, speech: more.some(n => n.type === 'ready' && n.speech)}, events: News[] = body.user
        ? [ready]
        : [USER_NEWS, GROUP_CHAT, DIRECT_BOT_CHAT, DIRECT_BOB_CHAT, ...more, ready];
      return route.fulfill({
        status: 200,
        contentType: 'text/event-stream; charset=utf-8',
        headers: {'Cache-Control': 'no-cache'},
        body: sse(events),
      });
    }

    if (path === '/version') {
      return json(route, {version: '0.1.0', oldest: {web: 1, ios: 1, android: 1}, download: {ios: null, android: null}, clients: {windows: {version: '1.0.0', size: 3536059}, linux: {version: '1.0.0', size: 9120000}, android: {version: '1.1', size: 14015964}}});
    }
    if (path === '/presence' && method === 'POST') {
      return json(route, {});
    }

    const ctx: MockRequest = {route, url, path, method};
    for (const handle of HANDLERS) {
      const res = handle(ctx);
      if (res) return res;
    }

    unmocked.push(`${method} ${path}`);
    return json(route, {code: 'not_found', message: `Unmocked endpoint: ${method} ${path}`}, 404);
  });

  return unmocked;
}
