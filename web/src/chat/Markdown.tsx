import {cloneElement, isValidElement, memo, useEffect, useMemo, useState, useSyncExternalStore, type ComponentProps, type MouseEvent, type ReactElement} from 'react';
import {WrapText} from 'lucide-react';
import {fileUrl, useAuthMedia} from '@/api';
import {Chip} from './chips';
import {piecesOf, type Callable} from './mentions';
import {fileLink, isPath} from './paths';
import {defaultRemarkPlugins, Streamdown, type Components, type PluginConfig, type StreamdownTranslations} from 'streamdown';

// Answers are Markdown. Code colours, formulas and diagrams are heavy, so each is loaded when the first answer needs it.

const plugins: PluginConfig = {};
const NEEDS: Array<[keyof PluginConfig, RegExp, () => Promise<PluginConfig>]> = [
  ['code', /```/, async () => ({code: (await import('@streamdown/code')).code as PluginConfig['code']})],
  ['math', /\$\$|\\\[|\\\(/, async () => { await import('katex/dist/katex.min.css'); return {math: (await import('@streamdown/math')).createMathPlugin({singleDollarTextMath: false}) as PluginConfig['math']}; }],
  ['mermaid', /```mermaid/, async () => ({mermaid: (await import('@streamdown/mermaid')).mermaid as PluginConfig['mermaid']})],
];
function usePlugins(text: string) {
  const [have, setHave] = useState(plugins), missing = NEEDS.filter(([name, sign]) => !have[name] && sign.test(text)).map(([name]) => name).join();
  useEffect(() => {
    if (!missing) return;
    let on = true;
    void Promise.all(NEEDS.filter(([name]) => missing.split(',').includes(name)).map(async ([, , load]) => Object.assign(plugins, await load())))
      .then(() => { if (on) setHave({...plugins}); }, () => { /* no network: it stays plain */ });
    return () => { on = false; };
  }, [missing]);
  return have;
}

const WORDS: Partial<StreamdownTranslations> = {
  close: '关闭', copied: '已复制', copyCode: '复制', copyLink: '复制链接', copyTable: '复制表格', copyTableAsCsv: '复制为 CSV', copyTableAsMarkdown: '复制为 Markdown', copyTableAsTsv: '复制为 TSV',
  downloadDiagram: '下载图表', downloadDiagramAsMmd: '下载为 MMD', downloadDiagramAsPng: '下载为 PNG', downloadDiagramAsSvg: '下载为 SVG', downloadFile: '下载', downloadImage: '下载图片', downloadTable: '下载表格',
  downloadTableAsCsv: '下载为 CSV', downloadTableAsMarkdown: '下载为 Markdown', errorMermaid: '图表渲染失败', exitFullscreen: '退出全屏', imageNotAvailable: '图片加载失败', mermaidAriaLabel: '图表',
  resetView: '还原', viewFullscreen: '全屏', zoomIn: '放大', zoomOut: '缩小',
};
/** Formulas are also written \[ \] and \( \); the renderer knows $$. Code stays as it is. */
const formulas = (text: string) => (/\\[[(]/.test(text) ? text.split(/(```[\s\S]*?(?:```|$)|`[^`\n]*`)/).map((piece, k) => (k % 2 ? piece
  : piece.replace(/\\\[([\s\S]+?)\\\]/g, (_, f) => `$$${f}$$`).replace(/\\\((.+?)\\\)/g, (_, f) => `$$${f}$$`))).join('') : text);

const watchLook = (told: () => void) => { const watch = new MutationObserver(told); watch.observe(document.documentElement, {attributeFilter: ['data-theme']}); return () => watch.disconnect(); };
const isDark = () => document.documentElement.dataset.theme === 'dark';

/** A picture kept on this server: the app has to sign in for it. */
function Kept({src, alt}: ComponentProps<'img'>) {
  const id = /^\/api\/files\/(\w+)$/.exec(String(src))?.[1], there = useAuthMedia(id ? fileUrl(id) : null);
  return <img src={id ? there ?? undefined : src} alt={alt} loading="lazy" />;
}

/** A piece of code, whose lines can be wrapped. */
function Pre({children}: ComponentProps<'pre'>) {
  const [wrap, setWrap] = useState(false), code = isValidElement(children) ? children as ReactElement<{className?: string}> : null;
  if (!code) return <pre>{children}</pre>;
  const block = cloneElement(code, {'data-block': 'true'} as object);
  return /language-mermaid/.test(code.props.className ?? '') ? <div>{block}</div>
    : <div className="codebox" data-wrap={wrap || undefined}>{block}<button type="button" className="tap wrapbtn" aria-pressed={wrap} aria-label="自动换行" title="自动换行" onClick={() => setWrap(!wrap)}><WrapText className="i" /></button></div>;
}

/** Whoever may be called in it. `me` is marked, the others lead to `open`. */
export interface Calls { people: Callable[]; me?: string; open: (id: string) => void }
/** `onFile`: a link to a file on the Bot's computer was tapped. */
export default memo(function Markdown({text, live, onFile, calls}: {text: string; live?: boolean; onFile?: (path: string, line?: number) => void; calls?: Calls}) {
  const have = usePlugins(text), dark = useSyncExternalStore(watchLook, isDark), mermaid = useMemo(() => ({config: {theme: dark ? 'dark' as const : 'neutral' as const}}), [dark]);
  // The same component at every change of the text, or each link would be made anew.
  const kept = text.includes('](/api/files/');
  const remark = useMemo(() => [...(onFile ? WITH_PATHS : REMARK), ...(calls?.people.length ? [names(calls.people)] : [])], [onFile, calls]);
  const components = useMemo(() => ({...(kept ? {img: Kept} : {}), pre: Pre, a: ({href, children}: ComponentProps<'a'>) => {
    const who = href?.startsWith('/call?') ? new URLSearchParams(href.slice(6)).get('id') : null;
    if (who && calls) return <Chip me={who === calls.me} onClick={who === calls.me ? undefined : () => calls.open(who)}>{children}</Chip>;
    const to = href?.startsWith('/file?') ? new URLSearchParams(href.slice(6)) : null, path = to?.get('path');
    const open = (event: MouseEvent) => { event.preventDefault(); if (path) onFile?.(path, Number(to!.get('line')) || undefined); };
    return path ? <a href={href} onClick={open}>{children}</a> : <a href={href} target="_blank" rel="noopener noreferrer">{children}</a>;
  }}) as Components, [onFile, kept, calls]);
  return (
    <Streamdown className="say" plugins={have} translations={WORDS} isAnimating={live} parseIncompleteMarkdown={live} linkSafety={{enabled: false}} lineNumbers={false}
      controls={{table: false, mermaid: {panZoom: false}}} mermaid={mermaid} components={components} remarkPlugins={remark}>{formulas(text)}</Streamdown>
  );
});
interface Node { type: string; url?: string; value?: string; data?: object; children?: Node[] }
/** What is written as code and is the path of a file opens it: E:\\x\\a.rs, src/a.rs:12. Not inside a link, which leads somewhere already. */
const paths = () => (tree: Node) => {
  const walk = (node: Node) => {
    node.children = node.children?.map(child => (child.type === 'inlineCode' && isPath(child.value ?? '') ? {type: 'link', url: fileLink(child.value!), children: [child]} : child));
    node.children?.forEach(child => { if (child.type !== 'link') walk(child); });
  };
  walk(tree);
};
/** The names of those who are called, but not in code or in a link. */
const names = (people: Callable[]) => () => (tree: Node) => {
  const walk = (node: Node) => {
    node.children = node.children?.flatMap(child => (child.type !== 'text' || !child.value?.includes('@') ? [child] : piecesOf(child.value, people, false).map(p => {
      const text = {type: 'text', value: p.text};
      return p.who ? {type: 'link', url: `/call?${new URLSearchParams({id: p.who})}`, children: [text]} : text;
    })));
    node.children?.forEach(child => { if (child.type !== 'link') walk(child); });
  };
  walk(tree);
};
/** Before the cleaning, which throws away every address it does not know, D:\x and file: among them. */
const links = () => (tree: Node) => {
  const walk = (node: Node) => { if (node.url !== undefined && node.type !== 'image') { node.url = local(node.url); if (!node.url) node.data = {hName: 'span'}; } node.children?.forEach(walk); };
  walk(tree);
};
const REMARK = [...Object.values(defaultRemarkPlugins), links], WITH_PATHS = [...REMARK, paths];
/** Links to a file on the computer: D:\x\y.png, file:///D:/x, src/x.ts. Everything else is a web address or nothing. */
function local(url: string) {
  if (/^(https?:|mailto:)/i.test(url) || url.startsWith('#')) return url;
  if (/^(?!file:|[a-z]:)[a-z][a-z0-9+.-]+:/i.test(url)) return '';
  let path = url.replace(/^file:\/\/\/?/i, '');
  try { path = decodeURIComponent(path); } catch { /* it was not encoded */ }
  return fileLink(path);
}
