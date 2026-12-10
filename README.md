# UgaWindow

**Mission Control desktop 100% portátil** para o ecossistema **GitHub Copilot**, construído com **Tauri v2 (backend Rust + tokio)** e **Vue 3 + TypeScript + Tailwind CSS v4**.

Inspirado na experiência agent-first do **Antigravity**, **VS Code Agents Window** e **Linear/Zed**: abra pastas de projeto (ou inicie um **Chat livre** sem projeto), acompanhe pensamentos intermediários, chamadas de ferramentas e diffs em tempo real, aprove ações manualmente ou ative o **Autopilot**, e rode comandos em paralelo — tudo em uma pasta portátil sem instalador e sem tocar no Registro do Windows, persistindo seu histórico e configurações em `%APPDATA%\UgaWindow\` para não perder nada ao atualizar.

---

## Principais Recursos

- **100% Portátil (Windows 11):**
  - Compilação estática (`+crt-static`, zero dependência de VC++ Redistributable).
  - Todo o histórico, sessões, snapshots, logs (`logs/`) e perfil do WebView2 (`webview2/`) ficam salvos em `%APPDATA%\UgaWindow\` para preservar tudo entre atualizações (com migração automática única caso exista `./data/` legado).
  - Sidecar oficial do GitHub Copilot em `./bin/copilot.exe`.
- **GitHub Copilot Nativo (ACP):**
  - Catálogo dinâmico de modelos diretamente do runtime oficial, incluindo **Copilot Fusion** (`Standard` / `High` / `Max`), modelos individuais e seleção de **janela de contexto** (`Padrão` / `Longo 1M` via `--context long_context`).
  - **Timeline viva:** stream de raciocínio (*inner thoughts*) e respostas com renderização matemática **LaTeX / KaTeX** offline (`$...$`, `$$...$$`, `\(...\)`, `\[...\]` e blocos `math`), blocos de ferramentas com badge explícito de aprovação (`Aguardando aprovação` / `Aceito` / `Auto-aprovado` / `Recusado`), planos de execução ao vivo (`PlanChecklist`), cards de permissão limpos, **Fork** e **Restore / Rewind** de checkpoints de conversa + arquivos, além de comandos nativos (`/fork`, `/rewind`, `/usage`, `/context`, `/review`, `/security-review`, `/research`, `/fleet`).
  - **Queue & Steer:** enfileire prompts enquanto o agente trabalha (`Queue`) ou redirecione imediatamente (`Steer`).
- **Workspace & Ferramentas Integradas (sem exigir `git` ou VS Code):**
  - **Changes:** diff engine em Rust puro (`similar` + snapshots) com visualização Unified/Split com **Shiki** e reversão por arquivo.
  - **Arquivos:** árvore respeitando `.gitignore` + visualizador/editor interno com syntax highlight e `Ctrl+S`.
  - **Runner:** múltiplas abas paralelas em streaming ANSI com presets auto-detectados e envio de saída direto ao Copilot.
  - **Customizations & Automações:** gerencie `MCP Servers`, `Skills`, `Instructions`, `Agents`, `Hooks`, `Tools` e rotinas de 1 clique.
  - **Logs & Diagnóstico:** tráfego JSON-RPC completo em `./data/logs/acp-rpc-latest.jsonl` e pacote de diagnóstico em 1 clique.

---

## Como Usar a Versão Portátil (Release)

1. Baixe o arquivo `UgaWindow-v1.2.2-windows-x64-portable.zip` na página de [Releases](../../releases).
2. Extraia o `.zip` para qualquer pasta (ex.: `C:\Apps\UgaWindow\`).
3. Dê clique duplo em **`UgaWindow.exe`**.
   - Para testar a interface completa sem login no Copilot, execute via terminal: `.\UgaWindow.exe --mock`

### Primeiro Login no GitHub Copilot

1. Ao abrir o app sem autenticação, clique em **Entrar com Código de Dispositivo** (ou **Entrar via Navegador**).
2. Autorize sua conta GitHub Copilot no navegador usando o código exibido.
3. Clique em **Verificar Autenticação** para carregar os modelos da sua assinatura.

---

## Atalhos de Teclado

| Atalho | Ação |
| --- | --- |
| `Ctrl+P` / `Ctrl+K` | Command Palette (sessões, arquivos e ações) |
| `Ctrl+O` | Abrir pasta de projeto |
| `Ctrl+N` | Nova sessão |
| `Ctrl+B` | Mostrar/ocultar barra lateral |
| `Ctrl+Shift+D` | Abrir/fechar painel direito (`Changes`) |
| `Ctrl+Shift+A` | Alternar `Autopilot` na sessão atual |
| `Alt+←` / `Alt+→` | Voltar / avançar no histórico de navegação |
| `@` no composer | Mencionar arquivos do workspace (fuzzy search) |
| `/` no composer | Slash commands (`/plan`, `/agent`, `/new`, `/diff`, skills e automações) |

---

## Build a partir do Código-Fonte

Pré-requisitos de build: **Rust** (`cargo`), **Bun** (ou Node.js) e o binário `copilot.exe` para o sidecar portátil.

```powershell
# Validar frontend e backend
cd ui
bun install
bun x vue-tsc --noEmit
bun run build
cd ..

cargo check
cargo test --lib
cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol

# Gerar pasta portátil em dist/UgaWindow-tauri/
powershell -ExecutionPolicy Bypass -File scripts/package_portable_tauri.ps1
```

## Branches

- `feat/tauri-ui`: Interface atual em **Tauri v2 + Vue 3 + Tailwind CSS v4** (base da Release `v1.0.0`).
- `main`: Versão anterior em Rust puro com `eframe`/`egui`.
