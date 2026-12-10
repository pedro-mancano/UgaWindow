import MarkdownIt from 'markdown-it';
import { createHighlighter, type Highlighter } from 'shiki';
import type { ThemeMode } from '../types/ipc';

let highlighterPromise: Promise<Highlighter> | null = null;
let highlighterInstance: Highlighter | null = null;
const highlightCache = new Map<string, string>();

const SUPPORTED_LANGS = [
  'rust',
  'typescript',
  'javascript',
  'vue',
  'html',
  'css',
  'json',
  'toml',
  'yaml',
  'bash',
  'powershell',
  'python',
  'go',
  'markdown',
  'sql',
  'diff',
] as const;

export async function ensureShiki(): Promise<Highlighter> {
  if (highlighterInstance) return highlighterInstance;
  if (!highlighterPromise) {
    highlighterPromise = createHighlighter({
      themes: ['github-dark-default', 'github-light-default'],
      langs: [...SUPPORTED_LANGS],
    }).then((hl) => {
      highlighterInstance = hl;
      return hl;
    });
  }
  return highlighterPromise;
}

export function normalizeLang(raw: string): string {
  const l = raw.trim().toLowerCase();
  const aliases: Record<string, string> = {
    rs: 'rust',
    ts: 'typescript',
    tsx: 'typescript',
    js: 'javascript',
    jsx: 'javascript',
    sh: 'bash',
    shell: 'bash',
    ps1: 'powershell',
    pwsh: 'powershell',
    py: 'python',
    yml: 'yaml',
    md: 'markdown',
  };
  const mapped = aliases[l] ?? l;
  return (SUPPORTED_LANGS as readonly string[]).includes(mapped) ? mapped : 'text';
}

export function highlightCodeSync(code: string, lang: string, theme: ThemeMode): string {
  const safeLang = normalizeLang(lang);
  const shikiTheme = theme === 'Dark' ? 'github-dark-default' : 'github-light-default';
  const key = `${shikiTheme}:${safeLang}:${code}`;
  const cached = highlightCache.get(key);
  if (cached) return cached;

  if (!highlighterInstance || safeLang === 'text') {
    const escaped = escapeHtml(code);
    return `<pre class="shiki"><code>${escaped}</code></pre>`;
  }

  try {
    const html = highlighterInstance.codeToHtml(code, {
      lang: safeLang,
      theme: shikiTheme,
    });
    if (highlightCache.size > 400) highlightCache.clear();
    highlightCache.set(key, html);
    return html;
  } catch {
    return `<pre class="shiki"><code>${escapeHtml(code)}</code></pre>`;
  }
}

export function escapeHtml(str: string): string {
  return str
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}

export function renderMarkdown(source: string, theme: ThemeMode): string {
  const md = new MarkdownIt({
    html: false,
    linkify: true,
    breaks: true,
  });

  md.renderer.rules.fence = (tokens, idx) => {
    const token = tokens[idx];
    if (!token) return '';
    const lang = (token.info || '').trim().split(/\s+/)[0] || 'text';
    const rawCode = token.content;
    const highlighted = highlightCodeSync(rawCode, lang, theme);
  const encoded = encodeURIComponent(rawCode);
  return `<div class="uga-code-block"><div class="uga-code-header"><span>${escapeHtml(lang)}</span><button type="button" class="uga-code-copy" data-code="${encoded}">Copiar</button></div><div class="uga-code-body">${highlighted}</div></div>`;
  };

  md.renderer.rules.table_open = () => '<div class="uga-table-wrap"><table>';
  md.renderer.rules.table_close = () => '</table></div>';

  md.renderer.rules.link_open = (tokens, idx, options, _env, self) => {
    const token = tokens[idx];
    if (token) {
      const href = token.attrGet('href') ?? '';
      token.attrSet('data-uga-href', href);
      token.attrSet('title', href);
    }
    return self.renderToken(tokens, idx, options);
  };

  return md.render(source);
}

export function extFromPath(path: string): string {
  const dot = path.lastIndexOf('.');
  if (dot < 0 || dot === path.length - 1) return 'text';
  return normalizeLang(path.slice(dot + 1));
}
