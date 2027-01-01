// What a component is given: `fan`. It runs before the component's own code, in a frame that has no origin, no network and no
// storage. Everything goes through messages to the page around it, which checks all of it again.
(() => {
  'use strict';
  // ---- closing the ways out. The headers forbid most of them; WebRTC and frames have to be shut here.
  const tag = /<\/?\s*(?:iframe|frame|object|embed|link|meta|base|portal|fencedframe)|srcdoc/i, name = /(?:^|:)(?:iframe|frame|object|embed|link|meta|base|portal|fencedframe)$/i;
  const stop = () => { throw Error('组件里不能用这个功能'); };
  if (window.trustedTypes) trustedTypes.createPolicy('default', {createHTML: s => (tag.test(s) ? stop() : s), createScript: stop, createScriptURL: stop});
  for (const [k, at] of [['createElement', 0], ['createElementNS', 1]]) {
    const old = Document.prototype[k];
    Object.defineProperty(Document.prototype, k, {value(...a) { return name.test(String(a[at])) ? stop() : old.apply(this, a); }});
  }
  for (const k of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'WebTransport', 'open']) Object.defineProperty(window, k, {value: undefined});

  // ---- messages
  const page = window.parent, asked = new Map(); let count = 0, last = 0;
  const post = message => page.postMessage(message, '*');
  const ask = (what, args) => new Promise((yes, no) => { asked.set(++count, [yes, no]); post({ask: what, n: count, args}); });
  const data = new Map(), drawing = new Set(); let state = {me: '', members: [], preview: false, wide: false}, begun, clicks = [];
  const ready = new Promise(done => { begun = done; });
  const broken = error => post({error: String(error?.stack || error?.message || error).slice(0, 4000)});
  const redraw = () => { for (const f of drawing) try { const r = f(); r?.catch?.(broken); } catch (e) { broken(e); } };
  let waits = false; // several changes at once are drawn once
  // Drawing replaces what is there: a press would be lost if that happened before it was let go.
  let pressed = false, later = false;
  const changed = () => { if (pressed) later = true; else if (!waits) { waits = true; queueMicrotask(() => { waits = false; redraw(); }); } };
  const letGo = () => setTimeout(() => { pressed = false; if (later) { later = false; changed(); } });   // the click comes right after it
  addEventListener('pointerdown', () => { pressed = true; }, true);
  for (const end of ['pointerup', 'pointercancel', 'dragend', 'blur']) addEventListener(end, letGo, true);
  const take = ({collection, id, body, deleted, by_id, by_kind, created_at, updated_at}) => {
    if (!data.has(collection)) data.set(collection, new Map());
    deleted ? data.get(collection).delete(id) : data.get(collection).set(id, {...body, id, _by: by_id, _kind: by_kind, _at: created_at, _changed: updated_at});
  };
  addEventListener('error', e => broken(e.error || e.message));
  addEventListener('unhandledrejection', e => broken(e.reason));
  addEventListener('message', async ({source, data: m}) => {
    if (source !== page || !m || typeof m !== 'object') return;
    if (m.ping) return post({pong: m.ping});
    if (m.n) { const [yes, no] = asked.get(m.n) ?? []; asked.delete(m.n); return m.failed ? no?.(Error(m.failed)) : yes?.(m.result); }
    if (m.press !== undefined) { try { await buttons[m.press]?.run(); } catch (e) { broken(e); } return; }
    if (m.convert) { try { post({converted: fan.convert ? await fan.convert(m.convert.items, m.convert.from) : m.convert.items}); } catch (e) { post({failed: String(e?.message || e)}); } return; }
    if (m.state) {
      state = {...state, ...m.state};
      const html = document.documentElement;
      html.dataset.theme = state.theme ?? 'light'; html.toggleAttribute('data-wide', !!state.wide); html.style.setProperty('--bottom', `${state.bottom ?? 0}px`);
    }
    if (m.items) { if (m.fresh) data.clear(); m.items.forEach(take); }
    if (m.items && begun) { begun(); begun = null; }
    changed();
  });
  document.documentElement.dataset.theme = location.hash === '#dark' ? 'dark' : 'light';

  // ---- writing pages: text put into html`…` is always escaped
  class Html { constructor(text) { this.text = text; } toString() { return this.text; } }
  const esc = v => String(v ?? '').replace(/[&<>"']/g, c => ({'&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;'})[c]);
  const put = v => (v instanceof Html ? v.text : Array.isArray(v) ? v.map(put).join('') : v === false || v === null || v === undefined ? '' : esc(v));
  const html = (parts, ...values) => new Html(parts.reduce((out, part, i) => out + put(values[i - 1]) + part));
  const ICONS = /*icons*/{};
  const icon = (name, size) => new Html(`<svg class="i" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"${size ? ` style="width:${+size}px;height:${+size}px"` : ''}>${ICONS[name] ?? ''}</svg>`);

  const day = t => { const d = new Date(t); d.setHours(0, 0, 0, 0); return d.getTime(); };
  const moment = v => (typeof v === 'string' && /^\d{4}-\d\d-\d\d$/.test(v) ? new Date(`${v}T00:00`).getTime() : new Date(v).getTime());
  const own = new Map(), pictures = new Map(); let buttons = [];
  const items = c => [...(data.get(c)?.values() ?? [])];
  /** Shown at once; the answer of the page is what counts. */
  const write = async edits => {
    edits = edits.map(({collection, id, fields}) => ({collection, id: id ?? fan.id(), fields: fields ?? null}));
    for (const {collection, id, fields} of edits) {
      const old = data.get(collection)?.get(id), {_by = state.me, _kind = 'user', _at = Date.now(), ...body} = old ?? {};
      const next = {...body, ...fields}; for (const k in next) if (next[k] === null) delete next[k];
      take({collection, id, body: next, deleted: !fields, by_id: _by, by_kind: _kind, created_at: _at, updated_at: Date.now()});
    }
    changed();
    await ask('write', {edits});
    return edits[0]?.id;
  };

  const fan = {
    ready, html, icon,
    /** Call it with what draws the page; it is called again whenever something changed. */
    draw: f => { const all = () => ready.then(() => { const r = f(); if (r instanceof Html) { document.getElementById('app').innerHTML = r.text; load(); } }); drawing.add(all); all().catch(broken); },
    /** fan.click('.done', (element, event) => …) also for what is drawn later. */
    click: (selector, run) => { clicks.push([selector, run]); },
    get me() { return state.me; }, get members() { return state.members; }, get preview() { return state.preview; }, get wide() { return state.wide; }, get dark() { return state.theme === 'dark'; },
    member: id => state.members.find(m => m.id === id), name: id => state.members.find(m => m.id === id)?.name ?? (id ? '用户' : ''),
    face: (id, size = 28) => {
      const m = fan.member(id); if (!m) return new Html('');
      return m.path ? new Html(`<svg class="bot" viewBox="0 0 64 64" width="${+size}" height="${+size}" aria-hidden="true"><path d="${esc(m.path)}" fill="${esc(m.color)}"/><g fill="#17181b"><ellipse cx="25" cy="32" rx="3.7" ry="5"/><ellipse cx="39" cy="32" rx="3.7" ry="5"/></g></svg>`)
        : new Html(`<span class="person" aria-hidden="true" style="width:${+size}px;height:${+size}px;font-size:${size * .4}px;--h:${+m.hue}">${m.picture ? `<img src="${esc(m.picture)}" alt="">` : esc(m.letter)}</span>`);
    },
    /** Later ones sort behind earlier ones. */
    id: () => 'i_' + (Date.now() * 1000 + ++last % 1000).toString(36) + [...crypto.getRandomValues(new Uint8Array(8))].map(b => b.toString(16).padStart(2, '0')).join(''),
    items, item: (c, id) => data.get(c)?.get(id),
    put: (collection, fields, id) => write([{collection, id, fields}]), remove: (collection, id) => write([{collection, id}]), batch: write,
    /** fan's own forms, sheets and pictures. */
    edit: (collection, id, values) => ask('edit', {collection, id: typeof id === 'string' ? id : undefined, values: typeof id === 'object' ? id : values}), open: (collection, id) => ask('open', {collection, id}),
    form: form => ask('form', form), confirm: c => ask('confirm', typeof c === 'string' ? {title: c} : c), toast: text => ask('toast', {text}),
    pick: most => ask('pick', {most}), view: (ids, at = 0) => ask('view', {ids, at}), say: text => ask('say', {text}),
    bar: list => { buttons = list; post({bar: list.map(({icon, label}) => ({icon, label}))}); },
    image: id => { if (!pictures.has(id)) pictures.set(id, ask('image', {id}).then(blob => URL.createObjectURL(blob))); return pictures.get(id); },
    store: {get: k => own.get(k), set: (k, v) => { own.set(k, v); changed(); }},
    day: v => { const t = moment(v), n = Math.round((day(t) - day(Date.now())) / 864e5), d = new Date(t); return {0: '今天', 1: '明天', '-1': '昨天'}[n] ?? (d.getFullYear() === new Date().getFullYear() ? '' : `${d.getFullYear()} 年 `) + `${d.getMonth() + 1} 月 ${d.getDate()} 日`; },
    time: v => new Date(v).toLocaleTimeString('zh-CN', {hour: '2-digit', minute: '2-digit', hour12: false}),
    today: () => { const d = new Date(); return [d.getFullYear(), d.getMonth() + 1, d.getDate()].map(n => String(n).padStart(2, '0')).join('-'); },
    number: (n, digits = 2) => (+n || 0).toLocaleString('zh-CN', {maximumFractionDigits: digits}),
    convert: null,
  };
  // <img data-file="…"> shows a picture of the chat once it is near the screen.
  const near = new IntersectionObserver(seen => { for (const {isIntersecting, target} of seen) if (isIntersecting) { near.unobserve(target); fan.image(target.dataset.file).then(url => { target.src = url; }, () => {}); } }, {rootMargin: '300px'});
  const load = () => document.querySelectorAll('img[data-file]:not([src])').forEach(img => near.observe(img));
  document.addEventListener('click', event => {
    for (const [selector, run] of clicks) {
      const element = event.target.closest(selector);
      if (element) { event.preventDefault(); try { const r = run(element, event); r?.catch?.(broken); } catch (e) { broken(e); } return; }
    }
  });
  // Links would replace the component by another page.
  document.addEventListener('click', event => { const a = event.target.closest('a[href]'); if (a) { event.preventDefault(); if (/^https?:/.test(a.href)) ask('link', {url: a.href}).catch(() => {}); } }, true);
  document.addEventListener('submit', event => event.preventDefault(), true);
  window.fan = fan; window.html = html;
  addEventListener('DOMContentLoaded', () => { if (!document.getElementById('app')) { const div = document.createElement('div'); div.id = 'app'; document.body.prepend(div); } post({loaded: true}); });
})();
