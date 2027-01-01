import assert from 'node:assert/strict';
import {describe, it} from 'node:test';
import {isPickingFiles, pickFiles, subscribePickingFiles} from '@/device';

class FakeInput {
  type = '';
  multiple = false;
  accept = '';
  tabIndex = 0;
  capture = '';
  style: Record<string, string> = {};
  files: File[] | null = null;
  connected = false;
  clicked = 0;
  attrs: Record<string, string> = {};
  private listeners = new Map<string, Set<() => void>>();

  setAttribute(k: string, v: string) { this.attrs[k] = v; }
  addEventListener(type: string, fn: () => void) {
    let set = this.listeners.get(type);
    if (!set) this.listeners.set(type, set = new Set());
    set.add(fn);
  }
  removeEventListener(type: string, fn: () => void) { this.listeners.get(type)?.delete(fn); }
  dispatch(type: string) { for (const fn of [...(this.listeners.get(type) ?? [])]) fn(); }
  click() { this.clicked += 1; }
  remove() { this.connected = false; }
}

describe('device/pickFiles', () => {
  it('attaches input to DOM, marks picking while open, and cleans up after change', async () => {
    const appended: FakeInput[] = [];
    const winListeners = new Map<string, Set<() => void>>();
    const prevDoc = globalThis.document;
    const prevWin = globalThis.window;

    Object.defineProperty(globalThis, 'document', {
      configurable: true,
      value: {
        body: {
          appendChild(el: FakeInput) { el.connected = true; appended.push(el); return el; },
        },
        createElement(tag: string) {
          assert.equal(tag, 'input');
          return new FakeInput();
        },
      },
    });
    Object.defineProperty(globalThis, 'window', {
      configurable: true,
      value: {
        setTimeout: globalThis.setTimeout.bind(globalThis),
        clearTimeout: globalThis.clearTimeout.bind(globalThis),
        addEventListener(type: string, fn: () => void) {
          let set = winListeners.get(type);
          if (!set) winListeners.set(type, set = new Set());
          set.add(fn);
        },
        removeEventListener(type: string, fn: () => void) { winListeners.get(type)?.delete(fn); },
      },
    });

    const events: boolean[] = [];
    const off = subscribePickingFiles(() => events.push(isPickingFiles()));
    try {
      const pending = pickFiles({accept: 'image/*', many: true});
      assert.equal(appended.length, 1);
      const input = appended[0];
      assert.equal(input.connected, true);
      assert.equal(input.clicked, 1);
      assert.equal(isPickingFiles(), true);
      assert.deepEqual(events, [true]);

      const fakeFile = {name: 'IMG_0050.png'} as File;
      // The focus comes back long before a video is ready: the page is free again, and what is chosen still arrives.
      for (const fn of winListeners.get('focus') ?? []) fn();
      await new Promise(resolve => setTimeout(resolve, 1100));
      assert.equal(isPickingFiles(), false);
      assert.equal(input.connected, true);

      input.files = [fakeFile];
      input.dispatch('change');

      const result = await pending;
      assert.deepEqual(result, [fakeFile]);

      await new Promise(resolve => setTimeout(resolve, 10));
      assert.equal(input.connected, false);
      assert.equal(isPickingFiles(), false);
      assert.deepEqual(events, [true, false]);
    } finally {
      off();
      Object.defineProperty(globalThis, 'document', {configurable: true, value: prevDoc});
      Object.defineProperty(globalThis, 'window', {configurable: true, value: prevWin});
    }
  });
});
