// Pure helpers for classifying and safely preparing non-image file previews.

export type PreviewKind = 'image' | 'pdf' | 'word' | 'excel' | 'html' | 'markdown' | 'code' | 'text' | 'download';

export const MAX_PREVIEW_BYTES = 2 * 1024 * 1024;
/** Word and Excel: these are packed, and take many times as much once they are opened. */
export const MAX_OFFICE_BYTES = 20 * 1024 * 1024;
export const MAX_TEXT_DISPLAY_CHARS = 512 * 1024;

const IMAGE_MIME = /^image\/(png|jpe?g|gif|webp|avif)$/i;
const IMAGE_EXT = /\.(png|jpe?g|gif|webp|avif)$/i;
const HTML_EXT = /\.(html?|xhtml)$/i;
const MARKDOWN_EXT = /\.(md|markdown|mdx)$/i;
const PDF_EXT = /\.pdf$/i;
/** What is newer than 2007. The older kinds are written in another way. */
const WORD_EXT = /\.(docx|docm|dotx)$/i;
const EXCEL_EXT = /\.(xlsx|xlsm|xltx)$/i;
const TEXT_EXT = /\.(txt|log|out|err|diff|patch)$/i;
const CODE_EXT = /\.(ts|tsx|js|jsx|mjs|cjs|rs|py|go|java|kt|kts|swift|c|h|cc|cpp|hpp|cs|css|scss|sass|less|json|jsonc|toml|ya?ml|xml|svg|sql|sh|bash|zsh|ps1|psm1|bat|cmd|ini|conf|cfg|env|properties|vue|svelte|rb|php|lua|r|csv|tsv|graphql|gql|proto|dockerfile|makefile|gitignore)$/i;
const KNOWN_TEXT_NAMES = /^(dockerfile|makefile|readme|license|notice|changelog|\.gitignore|\.env(\..+)?)$/i;

function bareMime(mime?: string): string {
  return (mime || '').split(';')[0].trim().toLowerCase();
}

function baseName(name: string): string {
  return name.split(/[\\/]/).pop() || name;
}

export function previewKind(name: string, mime?: string): PreviewKind {
  const m = bareMime(mime);
  const file = baseName(name);
  if (IMAGE_MIME.test(m) || (IMAGE_EXT.test(file) && (!m || m === 'application/octet-stream'))) return 'image';
  if (m === 'application/pdf' || PDF_EXT.test(file)) return 'pdf';
  if (WORD_EXT.test(file) || m === 'application/vnd.openxmlformats-officedocument.wordprocessingml.document') return 'word';
  if (EXCEL_EXT.test(file) || m === 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet') return 'excel';
  if (m === 'text/html' || m === 'application/xhtml+xml' || HTML_EXT.test(file)) return 'html';
  if (m === 'text/markdown' || MARKDOWN_EXT.test(file)) return 'markdown';
  if (CODE_EXT.test(file) || KNOWN_TEXT_NAMES.test(file) || m === 'application/json' || m === 'application/xml' || m === 'text/javascript' || m === 'application/javascript' || m === 'text/css' || m === 'text/csv') return 'code';
  if (TEXT_EXT.test(file) || (m.startsWith('text/') && m !== 'text/html' && m !== 'text/markdown')) return 'text';
  return 'download';
}

export function isInlinePreviewable(kind: PreviewKind): kind is 'html' | 'markdown' | 'code' | 'text' {
  return kind === 'html' || kind === 'markdown' || kind === 'code' || kind === 'text';
}

export const isOffice = (kind: PreviewKind): kind is 'word' | 'excel' => kind === 'word' || kind === 'excel';

export function previewLabel(kind: PreviewKind): string {
  switch (kind) {
    case 'html': return 'HTML';
    case 'markdown': return 'Markdown';
    case 'code': return '代码';
    case 'text': return '文本';
    case 'pdf': return 'PDF';
    case 'word': return 'Word';
    case 'excel': return 'Excel';
    case 'image': return '图片';
    default: return '';
  }
}

export function looksBinary(bytes: Uint8Array): boolean {
  const limit = Math.min(bytes.length, 4096);
  for (let i = 0; i < limit; i++) {
    if (bytes[i] === 0) return true;
  }
  return false;
}

export function isJsonFile(name: string, mime?: string): boolean {
  return /\.(json|jsonc)$/i.test(baseName(name)) || bareMime(mime) === 'application/json';
}

export function formatPreviewText(raw: string, name: string, mime?: string, line?: number): {text: string; truncated: boolean; formatted: boolean} {
  let text = raw;
  let formatted = false;
  // Its lines have to stay the ones that were meant.
  if (line) return {text, truncated: false, formatted};
  if (isJsonFile(name, mime) && raw.length <= MAX_TEXT_DISPLAY_CHARS) {
    try {
      text = JSON.stringify(JSON.parse(raw), null, 2);
      formatted = true;
    } catch {
      // Keep original text when invalid JSON or JSONC.
    }
  }
  if (text.length > MAX_TEXT_DISPLAY_CHARS) {
    return {text: text.slice(0, MAX_TEXT_DISPLAY_CHARS), truncated: true, formatted};
  }
  return {text, truncated: false, formatted};
}
