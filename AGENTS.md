# AGENTS.md — UgaWindow (Branch `feat/tauri-ui`)

Aplicação desktop **100% portátil** em **Tauri v2 (backend Rust) + Vue 3 + TypeScript + Tailwind CSS v4** estilo **Antigravity / VS Code Agents Window / Linear**, dedicada exclusivamente ao runtime oficial do **GitHub Copilot**.

## Regras Inegociáveis

1. **100% Portátil e Zero Dependências Instaláveis**
   - O app roda direto de uma pasta portátil autocontida (`dist/UgaWindow-tauri/`) sem instalador, sem tocar no Registro do Windows e sem exigir nada pré-instalado (zero Electron, zero Node.js em runtime, usando o WebView2 nativo do Windows 11).
   - **Compilação estática no Windows:** `.cargo/config.toml` usa `-C target-feature=+crt-static` para `x86_64-pc-windows-msvc`.
   - **Armazenamento persistente de usuário:** Configurações (`settings.json`), estado (`state.json`), projetos, sessões, snapshots, logs, perfil do WebView2 (`webview2/`) e cache do Copilot ficam gravados em `%APPDATA%\UgaWindow\` (`$XDG_DATA_HOME/UgaWindow` no Linux) para sobreviverem a atualizações do executável portátil, com migração automática única caso exista um diretório legado `./data/`. Flags como `--data-dir` continuam permitindo sobrescrever o diretório em testes.
   - **Copilot Sidecar Portátil:** Resolver nesta ordem: (1) `./bin/copilot.exe` (`./bin/copilot` no Linux) ao lado do executável, (2) caminho configurado pelo usuário, (3) `PATH` do sistema. Apontar `COPILOT_HOME`, `COPILOT_CACHE_HOME` e `--log-dir` para `<data_dir>/copilot/` e `COPILOT_AUTO_UPDATE=false`.
   - **Sem dependência obrigatória de Git ou VS Code:** Cálculo de diffs/changes (`similar` + snapshot engine) e visualização/edição de arquivos (`Shiki` no frontend + leitura/escrita Rust) funcionam **100% sem `git` ou `code`**. Se `git` ou editores existirem no sistema, atuam apenas como aprimoramento opcional (Git Worktrees ou `Open IDE`).

2. **Foco 100% GitHub Copilot**
   - Proibido adicionar adaptadores para provedores externos.
   - Catálogo de modelos **100% dinâmico** consultado do runtime oficial via ACP — incluindo **Copilot Fusion** (`Standard` / `High` / `Max`) e modelos exclusivos da assinatura.

3. **Arquitetura Tauri v2 + Vue 3 Limpa**
   - **Backend Rust (`src/` + `src-tauri/`):** Toda lógica de negócio (`core`, `copilot`, `workspace`, `runner`, `customizations`) reside no Rust com `tokio` assíncrono e comunicação via `#[tauri::command]` + `app.emit(...)`.
   - **Frontend (`ui/`):** Vue 3 (`<script setup lang="ts">`) + Pinia + Tailwind CSS v4 + `lucide-vue-next` + `markdown-it` + `shiki` + fontes locais `@fontsource/inter` e `@fontsource/jetbrains-mono`. Zero `any` em TypeScript.
   - **Frameless Window:** `decorations: false` com `data-tauri-drag-region`, bordas sutis e controles nativos via `@tauri-apps/api/window`.

4. **Desacoplamento e Testabilidade**
   - Toda comunicação com o Copilot fica atrás da trait `CopilotBackend`.
   - Manter `RealCopilotBackend` e `MockBackend` (`--mock`) funcionais para testes automatizados e validação completa da UI sem login.

5. **Portabilidade e Tratamento de Erros**
   - Código cross-platform Windows/Linux usando `std::path::PathBuf` (sem separadores hardcoded).
   - Proibido `.unwrap()` e `.expect()` em código de produção (`deny(clippy::unwrap_used, clippy::expect_used)` fora de `#[cfg(test)]`); usar `thiserror`/`anyhow` com propagação explícita e retornar `Result<T, String>` nos comandos Tauri.

## Definição de Pronto (DoD)

Nenhuma entrega é considerada concluída sem executar e aprovar:
- `bun x vue-tsc --noEmit` e `bun run build` (em `ui/`)
- `cargo check` e `cargo clippy --all-targets` e `cargo test` (raiz e `src-tauri/`)
- Empacotamento portátil via `scripts/package_portable_tauri.ps1` e `--smoke-test`.

## Referências do Workspace

- Auditoria do ambiente: `docs/ENV_AUDIT.md`
- Especificação verificada do protocolo ACP: `docs/COPILOT_PROTOCOL.md`
- Skills locais em `.agents/skills/`: `tauri-v2-rust-bridge`, `vue3-agent-design-system`, `copilot-runtime-acp`.
