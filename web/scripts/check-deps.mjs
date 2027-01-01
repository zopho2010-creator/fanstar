import fs from 'node:fs';
import path from 'node:path';

const SRC = path.resolve(import.meta.dirname, '../src');

// Known bidirectional directory edges kept explicitly visible so new cycles cannot sneak in silently.
const ALLOWED_CYCLES = new Set([
  'chat<->pages',
  'chat<->panel',
  'lib<->ui',
  'memory<->panel',
  'pages<->panel',
  'sync<->ui',
]);

function walk(dir, out = []) {
  for (const entry of fs.readdirSync(dir, {withFileTypes: true})) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) walk(full, out);
    else if (/\.(ts|tsx)$/.test(entry.name)) out.push(full);
  }
  return out;
}

const edges = new Map();
const lazyTargets = new Set();
const staticImports = new Set();

for (const file of walk(SRC)) {
  const rel = path.relative(SRC, file).replaceAll('\\', '/');
  const from = rel.includes('/') ? rel.split('/')[0] : 'root';
  const text = fs.readFileSync(file, 'utf8');

  for (const m of text.matchAll(/from\s+['"]@\/([^'"]+)['"]/g)) {
    const target = m[1];
    staticImports.add(target);
    const to = target.split('/')[0];
    if (from === to) continue;
    if (!edges.has(from)) edges.set(from, new Set());
    edges.get(from).add(to);
  }
  for (const m of text.matchAll(/import\(\s*['"]@\/([^'"]+)['"]\s*\)/g)) {
    lazyTargets.add(m[1]);
  }
}

const cycles = new Set();
for (const [a, targets] of edges) {
  for (const b of targets) {
    if (edges.get(b)?.has(a)) {
      cycles.add([a, b].sort().join('<->'));
    }
  }
}

const unexpected = [...cycles].filter(c => !ALLOWED_CYCLES.has(c));
const mixedLazy = [...lazyTargets].filter(t => staticImports.has(t));

let failed = false;
if (unexpected.length) {
  console.error('Unexpected directory dependency cycles:', unexpected);
  failed = true;
}
if (mixedLazy.length) {
  console.error('Modules both statically and dynamically imported:', mixedLazy);
  failed = true;
}
// Written once: whoever needs one of these takes the shared one, so that no page has its own that behaves differently.
const ONCE = [
  [/@base-ui\/react\/toggle|className="seg\b/, /^ui\//, 'one of a few side by side: Seg in ui/parts.tsx'],
  [/type="file"|type: 'file'/, /^device\//, 'choosing files: pickFiles in device/'],
  [/navigator\.share\b/, /^device\//, 'sharing: share in device/'],
  [/aria-label="(更换头像|修改名称|修改备注)"/, /^ui\/parts\.tsx$/, 'changing a face or a name: FaceEdit, Hero and Page in ui/parts.tsx'],
  [/title: '(名称|群名称|话题名称|备注)'/, /^(pages\/names\.ts|ui\/edit\.tsx)$/, 'changing a name: pages/names.ts, or editName in ui/edit.tsx'],
  [/\/install\/(windows|android)/, /^(pages\/clients\.tsx|device\/update\.ts)$/, 'offering the apps: pages/clients.tsx'],
  [/\{(muted|pinned): [^}]*\}\)\);?.*setPref\(/, /^chat\/prefs\.ts$/, 'pinning and muting: setPrefs in chat/prefs.ts'],
];
for (const file of walk(SRC)) {
  const rel = path.relative(SRC, file).replaceAll('\\', '/');
  fs.readFileSync(file, 'utf8').split('\n').forEach((line, n) => {
    for (const [what, home, use] of ONCE) if (what.test(line) && !home.test(rel)) { console.error(`${rel}:${n + 1} has its own copy; ${use}`); failed = true; }
  });
}
if (failed) process.exit(1);

console.log(`check-deps ok (${cycles.size} known cycles tracked, 0 mixed static/lazy imports)`);
