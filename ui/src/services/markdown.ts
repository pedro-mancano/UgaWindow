import katex from 'katex';
import MarkdownIt from 'markdown-it';
import type StateBlock from 'markdown-it/lib/rules_block/state_block.mjs';
import type StateInline from 'markdown-it/lib/rules_inline/state_inline.mjs';
import { createHighlighter, type Highlighter } from 'shiki';
import type { ThemeMode } from '../types/ipc';

let highlighterPromise: Promise<Highlighter> | null = null;
let highlighterInstance: Highlighter | null = null;
const highlightCache = new Map<string, string>();
const mathCache = new Map<string, string>();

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
  'latex',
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
    tex: 'latex',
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

  if (!highlighterInstance || safeLang === 'text' || code.length > 40_000) {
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

export function renderLatex(tex: string, displayMode: boolean): string {
  const key = `${displayMode ? 'D' : 'I'}:${tex}`;
  const cached = mathCache.get(key);
  if (cached) return cached;

  const rendered = katex.renderToString(tex.trim(), {
    displayMode,
    throwOnError: false,
    strict: false,
    trust: false,
  });
  const html = displayMode ? `<div class="uga-math-block">${rendered}</div>` : rendered;
  if (mathCache.size > 400) mathCache.clear();
  mathCache.set(key, html);
  return html;
}

function isWhitespaceCode(code: number): boolean {
  return code === 0x20 || code === 0x09 || code === 0x0a || code === 0x0d;
}

function isDigitCode(code: number): boolean {
  return code >= 0x30 && code <= 0x39;
}

function findUnescapedSequence(src: string, start: number, max: number, seq: string): number {
  const seqLen = seq.length;
  let i = start;
  while (i + seqLen <= max) {
    if (src.charCodeAt(i) === 0x5c) {
      if (seq.charCodeAt(0) === 0x5c && src.startsWith(seq, i)) {
        return i;
      }
      i += 2;
      continue;
    }
    if (src.startsWith(seq, i)) {
      return i;
    }
    i += 1;
  }
  return -1;
}

function blockMathRule(
  state: StateBlock,
  startLine: number,
  endLine: number,
  silent: boolean,
): boolean {
  const lineStart = (state.bMarks[startLine] ?? 0) + (state.tShift[startLine] ?? 0);
  const lineEnd = state.eMarks[startLine] ?? 0;
  if ((state.sCount[startLine] ?? 0) - state.blkIndent >= 4) return false;

  const firstLine = state.src.slice(lineStart, lineEnd);
  let closeDelim: string | null = null;
  if (firstLine.startsWith('$$')) {
    closeDelim = '$$';
  } else if (firstLine.startsWith('\\[')) {
    closeDelim = '\\]';
  } else {
    return false;
  }

  let content = '';
  let nextLine = startLine;
  const openTrimmed = firstLine.slice(2);
  const sameLineClose = findUnescapedSequence(openTrimmed, 0, openTrimmed.length, closeDelim);

  if (sameLineClose !== -1) {
    const trailing = openTrimmed.slice(sameLineClose + 2).trim();
    if (trailing.length > 0) return false;
    content = openTrimmed.slice(0, sameLineClose);
  } else {
    let found = false;
    const lines = [openTrimmed];
    for (nextLine = startLine + 1; nextLine < endLine; nextLine += 1) {
      const lStart = (state.bMarks[nextLine] ?? 0) + (state.tShift[nextLine] ?? 0);
      const lEnd = state.eMarks[nextLine] ?? 0;
      if (lStart < lEnd && (state.sCount[nextLine] ?? 0) < state.blkIndent) {
        break;
      }
      const lineText = state.src.slice(lStart, lEnd);
      const closePos = findUnescapedSequence(lineText, 0, lineText.length, closeDelim);
      if (closePos !== -1) {
        const trailing = lineText.slice(closePos + 2).trim();
        if (trailing.length === 0) {
          lines.push(lineText.slice(0, closePos));
          found = true;
          break;
        }
      }
      lines.push(lineText);
    }
    if (!found) return false;
    content = lines.join('\n');
  }

  if (silent) return true;

  const oldParent = state.parentType;
  const oldLineMax = state.lineMax;
  state.parentType = 'container' as typeof state.parentType;
  state.lineMax = nextLine;

  const token = state.push('uga_math_block', 'div', 0);
  token.block = true;
  token.markup = closeDelim === '$$' ? '$$' : '\\[';
  token.content = content;
  token.map = [startLine, nextLine + 1];

  state.parentType = oldParent;
  state.lineMax = oldLineMax;
  state.line = nextLine + 1;
  return true;
}

function inlineMathRule(state: StateInline, silent: boolean): boolean {
  const pos = state.pos;
  const max = state.posMax;
  const src = state.src;
  const ch = src.charCodeAt(pos);

  // Suporta \[ ... \] e \( ... \)
  if (ch === 0x5c && pos + 1 < max) {
    const nextCh = src.charCodeAt(pos + 1);
    if (nextCh === 0x5b || nextCh === 0x28) {
      const displayMode = nextCh === 0x5b;
      const closeDelim = displayMode ? '\\]' : '\\)';
      const closePos = findUnescapedSequence(src, pos + 2, max, closeDelim);
      if (closePos === -1) return false;
      const content = src.slice(pos + 2, closePos);
      if (!content.trim()) return false;
      if (!silent) {
        const token = state.push(displayMode ? 'uga_math_block' : 'uga_math_inline', 'span', 0);
        token.markup = displayMode ? '\\[' : '\\(';
        token.content = content;
      }
      state.pos = closePos + 2;
      return true;
    }
    return false;
  }

  if (ch !== 0x24) return false;

  // $$ ... $$ inline/bloco dentro de parágrafo
  if (pos + 1 < max && src.charCodeAt(pos + 1) === 0x24) {
    const closePos = findUnescapedSequence(src, pos + 2, max, '$$');
    if (closePos === -1) return false;
    const content = src.slice(pos + 2, closePos);
    if (!content.trim()) return false;
    if (!silent) {
      const token = state.push('uga_math_block', 'div', 0);
      token.markup = '$$';
      token.content = content;
    }
    state.pos = closePos + 2;
    return true;
  }

  // $ ... $ inline (protegido contra valores monetários como $50 e $100)
  if (pos + 2 >= max) return false;
  const afterOpen = src.charCodeAt(pos + 1);
  if (isWhitespaceCode(afterOpen)) return false;

  const closePos = findUnescapedSequence(src, pos + 1, max, '$');
  if (closePos === -1 || closePos === pos + 1) return false;
  if (closePos + 1 < max && src.charCodeAt(closePos + 1) === 0x24) return false;

  const beforeClose = src.charCodeAt(closePos - 1);
  if (isWhitespaceCode(beforeClose)) return false;
  if (closePos + 1 < max && isDigitCode(src.charCodeAt(closePos + 1))) return false;

  const content = src.slice(pos + 1, closePos);
  if (!content.trim()) return false;

  if (!silent) {
    const token = state.push('uga_math_inline', 'span', 0);
    token.markup = '$';
    token.content = content;
  }
  state.pos = closePos + 1;
  return true;
}

interface MarkdownEnv {
  theme?: ThemeMode;
}

const mdRenderer = new MarkdownIt({
  html: false,
  linkify: true,
  breaks: true,
});

mdRenderer.block.ruler.before('fence', 'uga_math_block', blockMathRule, {
  alt: ['paragraph', 'reference', 'blockquote', 'list'],
});
mdRenderer.inline.ruler.before('escape', 'uga_math_inline', inlineMathRule);

mdRenderer.renderer.rules.uga_math_inline = (tokens, idx) => {
  const token = tokens[idx];
  return token ? renderLatex(token.content, false) : '';
};

mdRenderer.renderer.rules.uga_math_block = (tokens, idx) => {
  const token = tokens[idx];
  return token ? renderLatex(token.content, true) : '';
};

mdRenderer.renderer.rules.fence = (tokens, idx, _options, env: MarkdownEnv) => {
  const token = tokens[idx];
  if (!token) return '';
  const lang = (token.info || '').trim().split(/\s+/)[0] || 'text';
  const rawCode = token.content;
  if (lang.toLowerCase() === 'math') {
    return renderLatex(rawCode, true);
  }
  const highlighted = highlightCodeSync(rawCode, lang, env?.theme ?? 'Dark');
  const encoded = encodeURIComponent(rawCode);
  return `<div class="uga-code-block"><div class="uga-code-header"><span>${escapeHtml(lang)}</span><button type="button" class="uga-code-copy" data-code="${encoded}">Copiar</button></div><div class="uga-code-body">${highlighted}</div></div>`;
};

mdRenderer.renderer.rules.table_open = () => '<div class="uga-table-wrap"><table>';
mdRenderer.renderer.rules.table_close = () => '</table></div>';

mdRenderer.renderer.rules.link_open = (tokens, idx, options, _env, self) => {
  const token = tokens[idx];
  if (token) {
    const href = token.attrGet('href') ?? '';
    token.attrSet('data-uga-href', href);
    token.attrSet('title', href);
  }
  return self.renderToken(tokens, idx, options);
};

export function renderMarkdown(source: string, theme: ThemeMode): string {
  return mdRenderer.render(source, { theme } satisfies MarkdownEnv);
}

export function extFromPath(path: string): string {
  const dot = path.lastIndexOf('.');
  if (dot < 0 || dot === path.length - 1) return 'text';
  return normalizeLang(path.slice(dot + 1));
}
