---
name: vue3-agent-design-system
description: Design system e diretrizes de craft visual para a UI do UgaWindow em Vue 3 + Tailwind CSS v4 + Shiki + Lucide, inspirada no Antigravity, VS Code Agents Window e Linear/Zed.
---

# Vue 3 Agent Design System — UgaWindow

## 1. Tokens CSS Semânticos (`ui/src/styles/theme.css`)
- **Light Clean (`[data-theme="light"]`):**
  - `--bg-base: #FFFFFF` | `--bg-sidebar: #F7F8FA` | `--bg-elevated: #FFFFFF` | `--bg-hover: #F1F3F5`
  - `--border-subtle: #E6E8EC` | `--border-strong: #D0D7DE`
  - `--text-primary: #111827` | `--text-secondary: #5F6B7A` | `--text-tertiary: #94A3B8`
  - `--accent: #2563EB` | `--shadow-card: 0 1px 2px rgba(0, 0, 0, 0.04)`
- **Dark Modern (`[data-theme="dark"]`):**
  - `--bg-base: #0D1017` | `--bg-sidebar: #11151D` | `--bg-elevated: #161B24` | `--bg-hover: #1D2432`
  - `--border-subtle: #222938` | `--border-strong: #2E374B`
  - `--text-primary: #E6EDF3` | `--text-secondary: #9BA7B4` | `--text-tertiary: #647080`
  - `--accent: #4C8BF5` | `--shadow-card: 0 1px 3px rgba(0, 0, 0, 0.25)`

## 2. Tipografia & Densidade
- Fontes embutidas localmente via `@fontsource/inter` e `@fontsource/jetbrains-mono` (zero dependência de internet).
- Corpo do chat: `13.5px` (`leading-relaxed`, `line-height: 1.55`).
- UI densa (sidebar, tabs, botões): `12px`.
- Metadados, timestamps, badges, contadores: `11px` com `font-variant-numeric: tabular-nums`.
- Bordas hairline `1px solid var(--border-subtle)`, transições suaves `120ms ease`.

## 3. Regras de Craft Visual
- **Respostas do Copilot direto no canvas:** zero caixas pesadas ou bordas ao redor das respostas do assistente; manter respiro generoso e alinhamento limpo (`max-width: var(--timeline-max-w)`).
- **Ícones:** usar exclusivamente `lucide-vue-next` (`:stroke-width="1.6"`). Zero emojis ou caracteres Unicode improvisados como ícones.
- **Código & Diffs:** usar `shiki` (`github-dark-default` / `github-light-default`) com botão `Copiar` elegante no canto e realce translúcido verde/vermelho suave para linhas `+`/`-`.
- **Truncamento seguro:** todo item de lista (sessões, arquivos alterados, abas do runner) deve usar `min-w-0 flex-1 truncate` para nunca colidir com badges ou timestamps.
- **Scrollbars:** ultrafinas (`6px`), discretas e adaptadas ao tema.
