# AGENTS.md — UgaWindow

Aplicação desktop **100% portátil** em **Rust puro** (`eframe`/`egui` + `tokio`) estilo **Codex / Antigravity**, dedicada exclusivamente ao runtime oficial do **GitHub Copilot**.

## Regras Inegociáveis

1. **100% Portátil e Zero Dependências Instaláveis**
   - O app roda direto de uma pasta portátil autocontida (`dist/UgaWindow/`) sem instalador, sem tocar no Registro do Windows e sem exigir nada pré-instalado (nem VS Code, nem Git, nem VC++ Redistributable, nem Copilot global).
   - **Compilação estática no Windows:** `.cargo/config.toml` usa `-C target-feature=+crt-static` para `x86_64-pc-windows-msvc`.
   - **Armazenamento portátil:** Configurações, projetos, sessões, snapshots, cache e logs são gravados exclusivamente em `./data/` relativo ao diretório do executável (`std::env::current_exe()`), nunca em `%APPDATA%`. (Não habilitar feature `persistence` do `eframe`).
   - **Copilot Sidecar Portátil:** Resolver nesta ordem: (1) `./bin/copilot.exe` (`./bin/copilot` no Linux) ao lado do executável, (2) caminho configurado pelo usuário, (3) `PATH` do sistema. Apontar `COPILOT_HOME`, `COPILOT_CACHE_HOME` e `--log-dir` para `./data/copilot/` e `COPILOT_AUTO_UPDATE=false`.
   - **Sem dependência obrigatória de Git ou VS Code:** Cálculo de diffs/changes (`similar` + snapshot engine) e visualização/edição de arquivos (`syntect`) funcionam **100% nativamente em Rust puro**. Se `git` ou `code` existirem no sistema, atuam apenas como aprimoramento opcional (Git Worktrees ou "Abrir externamente").

2. **Foco 100% GitHub Copilot**
   - Proibido adicionar adaptadores para provedores externos.
   - Catálogo de modelos **100% dinâmico** consultado do runtime oficial via ACP — incluindo **Copilot Fusion** (`Standard` / `High` / `Max`) e modelos exclusivos da assinatura.

3. **Rust Nativo Puro & Thread da UI Sagrada**
   - Zero Electron, zero Chromium, zero WebView.
   - Nunca executar I/O de disco, rede, `git` ou subprocessos de forma síncrona na thread do `egui` (`eframe::App::update`).
   - Toda comunicação entre workers assíncronos e UI usa canais (`tokio::sync::mpsc` e `tokio::sync::oneshot`) acompanhados de `ctx.request_repaint()`.

4. **Desacoplamento e Testabilidade**
   - Toda comunicação com o Copilot fica atrás da trait `CopilotBackend`.
   - Manter `RealCopilotBackend` e `MockBackend` (`--mock`) funcionais para testes automatizados e validação completa da UI sem login.

5. **Portabilidade e Tratamento de Erros**
   - Código cross-platform Windows/Linux usando `std::path::PathBuf` (sem separadores hardcoded).
   - Proibido `.unwrap()` e `.expect()` em código de produção (`deny(clippy::unwrap_used, clippy::expect_used)` fora de `#[cfg(test)]`); usar `thiserror`/`anyhow` com propagação explícita.

## Definição de Pronto (DoD)

Nenhuma entrega é considerada concluída sem executar e aprovar:
- `cargo check`
- `cargo clippy --all-targets`
- `cargo test`

## Referências do Workspace

- Auditoria do ambiente: `docs/ENV_AUDIT.md`
- Especificação verificada do protocolo ACP: `docs/COPILOT_PROTOCOL.md`
- Skills locais em `.agents/skills/`: `rust-egui-tokio`, `egui-dark-modern-ui`, `copilot-runtime-acp`.
