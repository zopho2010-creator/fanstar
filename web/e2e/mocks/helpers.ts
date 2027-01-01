import type {Route} from '@playwright/test';
import type {News} from '../../src/protocol';

export const NOW = Date.UTC(2026, 11, 25, 6, 0, 0);
export const MIN = 60_000;
export const HOUR = 60 * MIN;
export const DAY = 24 * HOUR;

// A tiny valid 1x1 PNG encoded as bytes for sticker/image preview mocks.
export const TINY_PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
  'base64',
);

export const GLOBAL_LINES = ['正在思考', '查一下资料', '马上回来'];

export interface MockRequest {
  route: Route;
  url: URL;
  path: string;
  method: string;
}

export function sse(events: News[]) {
  return events.map(e => `data: ${JSON.stringify(e)}\n\n`).join('');
}

export function json(route: Route, data: unknown, status = 200) {
  return route.fulfill({
    status,
    contentType: 'application/json; charset=utf-8',
    headers: {'X-Request-Id': 'req_e2e_mock'},
    body: JSON.stringify(data),
  });
}
