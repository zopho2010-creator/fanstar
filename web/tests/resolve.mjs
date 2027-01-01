import fs from 'node:fs';
import {registerHooks} from 'node:module';
import path from 'node:path';
import {fileURLToPath, pathToFileURL} from 'node:url';

const SRC_DIR = path.resolve(import.meta.dirname, '../src');
const EXTS = ['.ts', '.tsx', '.js', '.mjs'];

function resolveFile(base) {
  for (const ext of EXTS) {
    if (fs.existsSync(base + ext)) return pathToFileURL(base + ext).href;
  }
  for (const ext of EXTS) {
    const idx = path.join(base, 'index' + ext);
    if (fs.existsSync(idx)) return pathToFileURL(idx).href;
  }
  return null;
}

registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier.startsWith('@/')) {
      const hit = resolveFile(path.join(SRC_DIR, specifier.slice(2)));
      if (hit) return {url: hit, shortCircuit: true};
    }
    if ((specifier.startsWith('./') || specifier.startsWith('../')) && context.parentURL?.startsWith('file:')) {
      const hasExt = path.extname(specifier) !== '';
      if (!hasExt) {
        const base = path.resolve(path.dirname(fileURLToPath(context.parentURL)), specifier);
        const hit = resolveFile(base);
        if (hit) return {url: hit, shortCircuit: true};
      }
    }
    return nextResolve(specifier, context);
  },
});
