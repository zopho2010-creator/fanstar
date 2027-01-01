import {cpSync, readFileSync} from 'node:fs';
import path from 'node:path';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import {defineConfig} from 'vite';

/** Characters, fonts and decoders that a PDF may ask for by name. Only read when one does. */
const pdf = {
  name: 'pdf-files', apply: 'build' as const,
  writeBundle({dir}: {dir?: string}) {
    const from = path.resolve(import.meta.dirname, 'node_modules/pdfjs-dist'), {version} = JSON.parse(readFileSync(path.join(from, 'package.json'), 'utf8'));
    for (const folder of ['cmaps', 'standard_fonts', 'wasm', 'iccs']) cpSync(path.join(from, folder), path.join(dir!, `assets/pdf-${version}`, folder), {recursive: true});
  },
};

// The gateway serves the built page. During development Vite serves it and passes /api on.
export default defineConfig({
  plugins: [react(), tailwindcss(), pdf],
  resolve: {alias: {'@': path.resolve(import.meta.dirname, 'src')}},
  build: {
    license: {fileName: 'licenses.md'}, // whose work is inside, with the texts
    cssTarget: ['chrome111', 'safari16.4'],
    chunkSizeWarningLimit: 700,
    assetsInlineLimit: 0,
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (!id.includes('node_modules')) return;
          if (/[/\\]node_modules[/\\](react|react-dom|react-router|react-router-dom|scheduler)[/\\]/.test(id)) return 'vendor-react';
          if (/[/\\]node_modules[/\\](@base-ui|@dnd-kit)[/\\]/.test(id)) return 'vendor-ui';
          if (/[/\\]node_modules[/\\]lucide-react[/\\]/.test(id)) return 'vendor-icons';
        },
      },
    },
  },
  server: {port: 5180, proxy: {'/api': {target: process.env.FAN_GATEWAY || 'http://127.0.0.1:8800', changeOrigin: false}}},
});
